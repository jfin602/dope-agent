//! Pinned Moonshine Small Streaming adapter, loaded in an owned child process.

use crate::voice::{MAX_WAV_BYTES, validate_wav};
use serde_json::Value;
use std::ffi::{CStr, CString, c_char, c_void};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const MANIFEST: &str = include_str!("../docs/tasks/c-managed-tts/release-manifest.json");
const MODEL: &str = "models/moonshine/small-streaming-en/quantized_26_11_02";
const LIBRARY: &str = "lib/moonshine_voice/libmoonshine.so";

#[repr(C)]
struct OptionPair {
    name: *const c_char,
    value: *const c_char,
}

// Layout from the pinned Moonshine C API v30000 transcript_line_t/transcript_t.
#[repr(C)]
struct TranscriptLine {
    text: *const c_char,
    audio_data: *const f32,
    audio_data_count: usize,
    start_time: f32,
    duration: f32,
    id: u64,
    is_complete: i8,
    is_updated: i8,
    is_new: i8,
    has_text_changed: i8,
    have_speakers_changed: i8,
    speaker_spans: *const c_void,
    speaker_span_count: u64,
    last_transcription_latency_ms: u32,
    words: *const c_void,
    word_count: u64,
}

#[repr(C)]
struct Transcript {
    lines: *const TranscriptLine,
    line_count: u64,
}

type Version = unsafe extern "C" fn() -> i32;
type Load = unsafe extern "C" fn(*const c_char, u32, *const OptionPair, u64, i32) -> i32;
type Transcribe = unsafe extern "C" fn(i32, *mut f32, u64, i32, u32, *mut *mut Transcript) -> i32;
type ErrorString = unsafe extern "C" fn(i32) -> *const c_char;
type Free = unsafe extern "C" fn(i32);

pub(crate) struct Moonshine {
    library: *mut c_void,
    handle: i32,
    transcribe: Transcribe,
    error_string: ErrorString,
    free: Free,
}

// The daemon serializes access through SpeechShared's mutex; the handle is never used concurrently.
unsafe impl Send for Moonshine {}

impl Moonshine {
    pub(crate) fn package_root() -> io::Result<PathBuf> {
        let executable = std::env::current_exe()?;
        executable
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .ok_or_else(|| io::Error::other("Moonshine package root unavailable"))
    }

    pub(crate) fn load(root: &Path) -> io::Result<Self> {
        verify_assets(root)?;
        let library_path = CString::new(root.join(LIBRARY).as_os_str().as_bytes())
            .map_err(|_| invalid("Invalid Moonshine library path"))?;
        let library =
            unsafe { libc::dlopen(library_path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if library.is_null() {
            return Err(io::Error::other("Pinned Moonshine library could not load"));
        }
        let result = (|| {
            let version: Version = symbol(library, b"moonshine_get_version\0")?;
            let load: Load = symbol(library, b"moonshine_load_transcriber_from_files\0")?;
            let transcribe: Transcribe =
                symbol(library, b"moonshine_transcribe_without_streaming\0")?;
            let error_string: ErrorString = symbol(library, b"moonshine_error_to_string\0")?;
            let free: Free = symbol(library, b"moonshine_free_transcriber\0")?;
            if unsafe { version() } != 30000 {
                return Err(invalid("Moonshine C API version differs from pinned 30000"));
            }
            let model = CString::new(root.join(MODEL).as_os_str().as_bytes())
                .map_err(|_| invalid("Invalid Moonshine model path"))?;
            let options = [OptionPair {
                name: c"ort_providers".as_ptr(),
                value: c"CPU".as_ptr(),
            }];
            let handle = unsafe { load(model.as_ptr(), 4, options.as_ptr(), 1, 30000) };
            if handle < 0 {
                return Err(io::Error::other(format!(
                    "Moonshine load failed: {}",
                    native_error(error_string, handle)
                )));
            }
            Ok(Self {
                library,
                handle,
                transcribe,
                error_string,
                free,
            })
        })();
        if result.is_err() {
            unsafe {
                libc::dlclose(library);
            }
        }
        result
    }

    pub(crate) fn transcribe(&mut self, wav: &[u8]) -> io::Result<String> {
        let (encoding, channels, rate, bits, data_bytes) = validate_wav(wav, MAX_WAV_BYTES)?;
        if (encoding, channels, rate, bits) != (1, 1, 16_000, 16) || data_bytes > 960_000 {
            return Err(invalid(
                "Moonshine requires at most 30 seconds of mono 16 kHz PCM16",
            ));
        }
        let pcm = pcm_data(wav, data_bytes)?;
        let mut samples = Vec::with_capacity(pcm.len() / 2);
        let mut peak = 0_i32;
        for sample in pcm.as_chunks::<2>().0 {
            let value = i16::from_le_bytes([sample[0], sample[1]]) as i32;
            peak = peak.max(value.abs());
            samples.push(value as f32 / 32768.0);
        }
        if peak <= 64 {
            return Err(invalid("Silent or near-silent microphone capture"));
        }
        let mut transcript = std::ptr::null_mut();
        let code = unsafe {
            (self.transcribe)(
                self.handle,
                samples.as_mut_ptr(),
                samples.len() as u64,
                16_000,
                0,
                &mut transcript,
            )
        };
        if code != 0 {
            return Err(io::Error::other(format!(
                "Moonshine transcription failed: {}",
                native_error(self.error_string, code)
            )));
        }
        if transcript.is_null() {
            return Err(invalid("Moonshine returned no final transcript"));
        }
        let result = unsafe { &*transcript };
        if result.lines.is_null() || result.line_count == 0 || result.line_count > 128 {
            return Err(invalid("Invalid or empty final transcript"));
        }
        let mut text = String::new();
        for line in unsafe { std::slice::from_raw_parts(result.lines, result.line_count as usize) }
        {
            if line.text.is_null() || line.is_complete == 0 {
                return Err(invalid("Moonshine returned incomplete final transcript"));
            }
            let bytes = unsafe { CStr::from_ptr(line.text) }.to_bytes();
            if bytes.len() > 4096 || text.len() + bytes.len() > 4096 {
                return Err(invalid("Moonshine final transcript exceeds 4096 bytes"));
            }
            let part = std::str::from_utf8(bytes)
                .map_err(|_| invalid("Moonshine transcript is not UTF-8"))?
                .trim();
            if !part.is_empty() {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(part);
            }
        }
        if text.is_empty() {
            return Err(invalid("Invalid or empty final transcript"));
        }
        Ok(text)
    }
}

pub(crate) fn worker_main(fd: i32, root: &Path) -> io::Result<()> {
    use std::io::{Read, Write};
    use std::os::fd::FromRawFd;
    use std::os::unix::net::UnixStream;
    let mut stream = unsafe { UnixStream::from_raw_fd(fd) };
    let mut model = Moonshine::load(root)?;
    stream.write_all(&[1])?;
    loop {
        let mut header = [0_u8; 12];
        match stream.read_exact(&mut header) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        }
        let id = u64::from_le_bytes(header[..8].try_into().unwrap());
        let len = u32::from_le_bytes(header[8..].try_into().unwrap()) as usize;
        if id == 0 || !(44..=MAX_WAV_BYTES).contains(&len) {
            return Err(invalid("Invalid Moonshine worker request"));
        }
        let mut wav = vec![0_u8; len];
        stream.read_exact(&mut wav)?;
        let result = model.transcribe(&wav);
        let mut response = Vec::with_capacity(13);
        response.extend_from_slice(&id.to_le_bytes());
        match result {
            Ok(text) => {
                response.push(1);
                response.extend_from_slice(&(text.len() as u32).to_le_bytes());
                stream.write_all(&response)?;
                stream.write_all(text.as_bytes())?;
            }
            Err(_) => {
                response.push(2);
                response.extend_from_slice(&0_u32.to_le_bytes());
                stream.write_all(&response)?;
            }
        }
    }
}

impl Drop for Moonshine {
    fn drop(&mut self) {
        unsafe {
            (self.free)(self.handle);
            libc::dlclose(self.library);
        }
    }
}

fn pcm_data(wav: &[u8], data_bytes: usize) -> io::Result<&[u8]> {
    let mut offset = 12;
    while offset + 8 <= wav.len() {
        let size = u32::from_le_bytes(wav[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let start = offset + 8;
        if &wav[offset..offset + 4] == b"data" {
            if size != data_bytes || !size.is_multiple_of(2) {
                return Err(invalid("Malformed PCM data chunk"));
            }
            return wav
                .get(start..start + size)
                .ok_or_else(|| invalid("Truncated PCM data chunk"));
        }
        offset = start
            .checked_add(size)
            .and_then(|end| end.checked_add(size % 2))
            .ok_or_else(|| invalid("Malformed WAV chunk"))?;
    }
    Err(invalid("WAV has no PCM data chunk"))
}

pub(crate) fn verify_assets(root: &Path) -> io::Result<()> {
    let manifest: Value = serde_json::from_str(MANIFEST).map_err(io::Error::other)?;
    if manifest["release_inputs"]["moonshine_wheel_version"] != "0.1.6"
        || manifest["release_inputs"]["moonshine_c_api_version"] != 30000
        || manifest["models"]["stt"]["architecture"] != "SMALL_STREAMING"
        || manifest["models"]["stt"]["variant"] != "quantized_26_11_02"
        || manifest["models"]["stt"]["device"] != "CPUExecutionProvider"
    {
        return Err(invalid("Unexpected pinned Moonshine manifest identity"));
    }
    let files = manifest["files"]
        .as_array()
        .ok_or_else(|| invalid("Missing Moonshine manifest files"))?;
    let selected: Vec<_> = files
        .iter()
        .filter(|entry| {
            entry["path"].as_str().is_some_and(|path| {
                path.starts_with(&format!("{MODEL}/"))
                    || path == LIBRARY
                    || path == "lib/moonshine_voice.libs/libonnxruntime-13ab8084.so.1"
            })
        })
        .collect();
    if selected.len() != 10 {
        return Err(invalid(
            "Moonshine manifest needs eight model files and two libraries",
        ));
    }
    for entry in selected {
        let path = entry["path"]
            .as_str()
            .ok_or_else(|| invalid("Invalid Moonshine manifest path"))?;
        let full = root.join(path);
        let metadata = fs::symlink_metadata(&full)
            .map_err(|_| invalid(format!("Missing Moonshine asset: {path}")))?;
        if !metadata.file_type().is_file() || Some(metadata.len()) != entry["bytes"].as_u64() {
            return Err(invalid(format!(
                "Moonshine asset size/type mismatch: {path}"
            )));
        }
        let output = Command::new("/usr/bin/sha256sum").arg(&full).output()?;
        if !output.status.success()
            || output.stdout.get(..64) != entry["sha256"].as_str().map(str::as_bytes)
        {
            return Err(invalid(format!("Moonshine asset SHA-256 mismatch: {path}")));
        }
    }
    Ok(())
}

fn symbol<T: Copy>(library: *mut c_void, name: &[u8]) -> io::Result<T> {
    let pointer = unsafe { libc::dlsym(library, name.as_ptr().cast()) };
    if pointer.is_null() {
        return Err(invalid(
            "Pinned Moonshine library lacks required C API symbol",
        ));
    }
    Ok(unsafe { std::mem::transmute_copy(&pointer) })
}

fn native_error(error_string: ErrorString, code: i32) -> String {
    let pointer = unsafe { error_string(code) };
    if pointer.is_null() {
        return format!("code {code}");
    }
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::process::Stdio;
    use std::time::Duration;

    #[test]
    fn malformed_and_silent_audio_fail_before_native_call() {
        assert!(pcm_data(b"bad", 2).is_err());
        let mut wav = Vec::from(&b"RIFF"[..]);
        wav.extend_from_slice(&38_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&16_000_u32.to_le_bytes());
        wav.extend_from_slice(&32_000_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&2_u32.to_le_bytes());
        wav.extend_from_slice(&0_i16.to_le_bytes());
        let (_, _, _, _, size) = validate_wav(&wav, MAX_WAV_BYTES).unwrap();
        assert_eq!(pcm_data(&wav, size).unwrap(), [0, 0]);
        assert!(Moonshine::load(Path::new("/nonexistent-dope-c3-assets")).is_err());
    }

    #[test]
    #[ignore = "requires the C1 staged native assets via DOPE_C3_TEST_STAGE"]
    fn pinned_native_fixture_reuses_handle_and_rejects_silence() {
        let root = std::env::var("DOPE_C3_TEST_STAGE").expect("C1 staged assets required");
        let root = Path::new(&root);
        let mut adapter = Moonshine::load(root).unwrap();
        let wav = fs::read(root.join("two_cities_16k.wav")).unwrap();
        let first = adapter.transcribe(&wav).unwrap();
        assert!(first.contains("best of times"), "{first}");
        assert_eq!(adapter.transcribe(&wav).unwrap(), first);
        let mut silent = wav;
        let (_, _, _, _, data_bytes) = validate_wav(&silent, MAX_WAV_BYTES).unwrap();
        let start = silent.len() - data_bytes;
        silent[start..].fill(0);
        assert!(
            adapter
                .transcribe(&silent)
                .unwrap_err()
                .to_string()
                .contains("Silent")
        );
    }

    #[test]
    fn corrupt_pinned_library_is_rejected_before_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join("lib/moonshine_voice.libs/libonnxruntime-13ab8084.so.1");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![0; 22_348_513]).unwrap();
        assert!(
            verify_assets(dir.path())
                .unwrap_err()
                .to_string()
                .contains("SHA-256 mismatch")
        );
    }

    #[test]
    #[ignore = "requires the C1 staged native assets via DOPE_C3_TEST_STAGE"]
    fn missing_and_corrupt_model_file_are_rejected() {
        let source =
            PathBuf::from(std::env::var("DOPE_C3_TEST_STAGE").expect("C1 staged assets required"));
        let dir = tempfile::tempdir().unwrap();
        let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
        for entry in manifest["files"].as_array().unwrap() {
            let path = entry["path"].as_str().unwrap();
            if path.starts_with(&format!("{MODEL}/"))
                || path == LIBRARY
                || path == "lib/moonshine_voice.libs/libonnxruntime-13ab8084.so.1"
            {
                let target = dir.path().join(path);
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                fs::hard_link(source.join(path), target).unwrap();
            }
        }
        let adapter = dir.path().join(MODEL).join("adapter.ort");
        fs::remove_file(&adapter).unwrap();
        assert!(
            verify_assets(dir.path())
                .unwrap_err()
                .to_string()
                .contains("Missing Moonshine asset")
        );
        fs::copy(source.join(MODEL).join("adapter.ort"), &adapter).unwrap();
        let mut bytes = fs::read(&adapter).unwrap();
        bytes[0] ^= 1;
        fs::write(&adapter, bytes).unwrap();
        assert!(
            verify_assets(dir.path())
                .unwrap_err()
                .to_string()
                .contains("SHA-256 mismatch")
        );
    }

    #[test]
    #[ignore = "requires an isolated speaker/monitor test and C1 staged assets"]
    fn isolated_monitor_capture_fixture() {
        let root = std::env::var("DOPE_C3_TEST_STAGE").expect("C1 staged assets required");
        let source = std::env::var("DOPE_C3_TEST_MONITOR").expect("selected monitor required");
        let sink = std::env::var("DOPE_C3_TEST_SINK").expect("selected sink required");
        let root = Path::new(&root);
        let fixture = fs::read(root.join("two_cities_16k.wav")).unwrap();
        let (_, _, _, _, fixture_bytes) = validate_wav(&fixture, MAX_WAV_BYTES).unwrap();
        let pcm = pcm_data(&fixture, fixture_bytes).unwrap();
        let (ready, events) = std::sync::mpsc::channel();
        let capture = crate::voice_capture::Capture::start(&source, &sink, move |event| {
            if matches!(event, crate::voice_capture::CaptureEvent::Ready) {
                let _ = ready.send(());
            }
        })
        .unwrap();
        events.recv_timeout(Duration::from_secs(5)).unwrap();
        let mut playback = Command::new("/usr/bin/pacat")
            .args([
                "--playback",
                "--raw",
                "--rate=16000",
                "--format=s16le",
                "--channels=1",
            ])
            .arg(format!("--device={sink}"))
            .arg("--client-name=dope-agent-c3-fixture")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        playback.stdin.take().unwrap().write_all(pcm).unwrap();
        assert!(playback.wait().unwrap().success());
        std::thread::sleep(Duration::from_millis(400));
        let wav = capture.stop().unwrap();
        let (_, _, _, _, bytes) = validate_wav(&wav, MAX_WAV_BYTES).unwrap();
        let peak = pcm_data(&wav, bytes)
            .unwrap()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (i16::from_le_bytes([pair[0], pair[1]]) as i32).abs())
            .max()
            .unwrap_or(0);
        println!(
            "source={source} sink={sink} captured_bytes={bytes} duration_ms={} peak_pcm16={peak}",
            bytes * 1000 / 32_000
        );
        let text = Moonshine::load(root).unwrap().transcribe(&wav).unwrap();
        println!("native_capture_final={text}");
        assert!(text.contains("best of times"), "{text}");
    }
}
