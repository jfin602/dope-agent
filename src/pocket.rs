//! Pinned Pocket Rust worker over an inherited private Unix socketpair.

use crate::voice::{MAX_TTS_BYTES, validate_wav};
use serde_json::Value;
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MANIFEST: &str = include_str!("../docs/tasks/c-managed-tts/release-manifest.json");
const POCKET_FILES: [&str; 5] = [
    "models/pocket/english_18m_2026-10.local.yaml",
    "models/pocket/model.safetensors",
    "models/pocket/tokenizer.model",
    "models/pocket/voices/alba.safetensors",
    "models/pocket/voices/anna.safetensors",
];
const WORKER: &str = "bin/pocket-tts-worker";

pub(crate) struct PocketWorker {
    child: Child,
    stream: UnixStream,
}

impl PocketWorker {
    pub(crate) fn pid(&self) -> u32 {
        self.child.id()
    }

    pub(crate) fn exited(&mut self) -> io::Result<bool> {
        Ok(self.child.try_wait()?.is_some())
    }

    pub(crate) fn package_root() -> io::Result<PathBuf> {
        std::env::current_exe()?
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .ok_or_else(|| io::Error::other("Pocket package root unavailable"))
    }

    pub(crate) fn start(root: &Path) -> io::Result<Self> {
        verify_assets(root)?;
        let (stream, child_stream) = UnixStream::pair()?;
        let child_fd = child_stream.as_raw_fd();
        let mut command = Command::new(root.join(WORKER));
        command
            .arg(child_fd.to_string())
            .arg(root)
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .env("HF_HUB_OFFLINE", "1")
            .env("RAYON_NUM_THREADS", "4");
        unsafe {
            command.pre_exec(move || {
                if libc::fcntl(child_fd, libc::F_SETFD, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn()?;
        drop(child_stream);
        let mut worker = Self { child, stream };
        worker
            .stream
            .set_read_timeout(Some(Duration::from_secs(30)))?;
        let mut ready = [0_u8; 1];
        if worker.stream.read_exact(&mut ready).is_err() || ready != [1] {
            return Err(io::Error::other(
                "Pinned Pocket worker failed to load full model and voices",
            ));
        }
        worker
            .stream
            .set_read_timeout(Some(Duration::from_millis(100)))?;
        worker
            .stream
            .set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(worker)
    }

    pub(crate) fn synthesize(
        &mut self,
        turn_id: u64,
        phrase_id: u32,
        text: &str,
        voice: &str,
        cancelled: &AtomicBool,
    ) -> io::Result<Vec<u8>> {
        if turn_id == 0 || phrase_id == 0 || text.is_empty() || text.len() > 6000 {
            return Err(invalid("Invalid Pocket request identity or text"));
        }
        let voice_id = match voice {
            "alba" => 0_u8,
            "anna" => 1_u8,
            _ => return Err(invalid("Pocket voice must be alba or anna")),
        };
        let mut header = [0_u8; 17];
        header[..8].copy_from_slice(&turn_id.to_le_bytes());
        header[8..12].copy_from_slice(&phrase_id.to_le_bytes());
        header[12] = voice_id;
        header[13..17].copy_from_slice(&(text.len() as u32).to_le_bytes());
        self.stream.write_all(&header)?;
        self.stream.write_all(text.as_bytes())?;
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut response = [0_u8; 16];
        read_cancellable(&mut self.stream, &mut response, cancelled, deadline)?;
        if response[..8] != turn_id.to_le_bytes() || response[8..12] != phrase_id.to_le_bytes() {
            return Err(invalid("Pocket worker returned wrong turn or phrase ID"));
        }
        let len = u32::from_le_bytes(response[12..16].try_into().unwrap()) as usize;
        if !(44..=MAX_TTS_BYTES).contains(&len) {
            return Err(invalid("Pocket worker failed or returned oversized WAV"));
        }
        let mut wav = vec![0_u8; len];
        read_cancellable(&mut self.stream, &mut wav, cancelled, deadline)?;
        let (encoding, channels, rate, bits, data_bytes) = validate_wav(&wav, MAX_TTS_BYTES)?;
        if (encoding, channels, rate, bits) != (1, 1, 24_000, 16) || data_bytes == 0 {
            return Err(invalid("Pocket worker returned wrong WAV format"));
        }
        Ok(wav)
    }
}

impl Drop for PocketWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_cancellable(
    stream: &mut UnixStream,
    output: &mut [u8],
    cancelled: &AtomicBool,
    deadline: Instant,
) -> io::Result<()> {
    let mut offset = 0;
    while offset < output.len() {
        if cancelled.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Pocket request cancelled",
            ));
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Pocket generation timed out",
            ));
        }
        match stream.read(&mut output[offset..]) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Pocket worker exited",
                ));
            }
            Ok(count) => offset += count,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(error),
        }
    }
    if cancelled.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Pocket request cancelled",
        ));
    }
    Ok(())
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn verify_assets(root: &Path) -> io::Result<()> {
    let manifest: Value = serde_json::from_str(MANIFEST).map_err(io::Error::other)?;
    if manifest["models"]["tts"]["variant"] != "english_18m_2026-10"
        || manifest["models"]["tts"]["device"] != "cpu"
        || manifest["release_inputs"]["pocket_source_commit"]
            != "a922b912dfa366975294afb568d815b305acde5d"
    {
        return Err(invalid("Unexpected pinned Pocket manifest identity"));
    }
    let files = manifest["files"]
        .as_array()
        .ok_or_else(|| invalid("Missing manifest files"))?;
    for path in POCKET_FILES.into_iter().chain([WORKER]) {
        let entry = files
            .iter()
            .find(|entry| entry["path"] == path)
            .ok_or_else(|| invalid("Missing pinned Pocket asset entry"))?;
        let full = root.join(path);
        let metadata = fs::symlink_metadata(&full)?;
        if !metadata.file_type().is_file() || metadata.len() != entry["bytes"].as_u64().unwrap_or(0)
        {
            return Err(invalid("Pinned Pocket asset size or type differs"));
        }
        let output = Command::new("/usr/bin/sha256sum").arg(&full).output()?;
        if !output.status.success()
            || output.stdout.get(..64) != entry["sha256"].as_str().map(str::as_bytes)
        {
            return Err(invalid("Pinned Pocket asset hash differs"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn missing_bundle_is_not_ready() {
        let root = tempfile::tempdir().unwrap();
        assert!(verify_assets(root.path()).is_err());
    }

    #[test]
    #[ignore = "requires DOPE_C4_TEST_STAGE with the pinned C1 assets and built worker"]
    fn native_alba_anna_reuse_cancel_and_corrupt_asset() {
        let root = PathBuf::from(std::env::var("DOPE_C4_TEST_STAGE").unwrap());
        let load_started = Instant::now();
        let mut worker = PocketWorker::start(&root).unwrap();
        println!(
            "Pocket worker load: {} ms",
            load_started.elapsed().as_millis()
        );
        let pid = worker.child.id();
        let flag = AtomicBool::new(false);
        for (turn, voice, text) in [
            (501, "alba", "Hello from the private Pocket worker."),
            (502, "anna", "Hello from the private Pocket worker."),
            (503, "alba", "Hello from the private Pocket worker."),
            (
                504,
                "alba",
                "What is two plus two? Answer in one short sentence.",
            ),
        ] {
            let started = Instant::now();
            let wav = worker.synthesize(turn, 1, text, voice, &flag).unwrap();
            let (_, _, rate, _, data) = validate_wav(&wav, MAX_TTS_BYTES).unwrap();
            println!(
                "Pocket {voice} request {turn}: {} bytes, {:.2} s WAV, {} ms",
                wav.len(),
                data as f64 / 48_000.0,
                started.elapsed().as_millis()
            );
            assert_eq!(rate, 24_000);
            assert!(data > 0);
            assert_eq!(worker.child.id(), pid);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let setter = Arc::clone(&cancel);
        let signal = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            setter.store(true, Ordering::Release);
        });
        let error = worker
            .synthesize(
                505,
                1,
                &"This is a cancellation test. ".repeat(50),
                "anna",
                &cancel,
            )
            .unwrap_err();
        signal.join().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        drop(worker);

        let broken = tempfile::tempdir().unwrap();
        for path in POCKET_FILES.into_iter().chain([WORKER]) {
            if path == "models/pocket/model.safetensors" {
                continue;
            }
            let dest = broken.path().join(path);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(root.join(path), &dest).unwrap();
        }
        assert!(verify_assets(broken.path()).is_err()); // Missing full weights.
        let weight = "models/pocket/model.safetensors";
        fs::copy(root.join(weight), broken.path().join(weight)).unwrap();
        let voice = broken.path().join("models/pocket/voices/anna.safetensors");
        let mut bytes = fs::read(&voice).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        fs::write(&voice, bytes).unwrap();
        assert!(verify_assets(broken.path()).is_err()); // Same-size corruption.
    }
}
