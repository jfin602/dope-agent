//! Bounded, same-user speech transfer over the agent's existing Unix socket.

use crate::ipc::socket_path;
use crate::protocol::{Request, Response, SpeechKind};
use crate::voice::{MAX_TTS_BYTES, MAX_WAV_BYTES, VoiceConfig, validate_wav};
use std::collections::VecDeque;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const FRAME_LIMIT: usize = 4096;
const CANCEL_HISTORY: usize = 128;

#[derive(Default)]
pub(crate) struct SpeechShared {
    state: Mutex<SpeechState>,
    pub(crate) synthesis: Mutex<()>,
    moonshine: Mutex<Option<crate::moonshine::Moonshine>>,
    pocket: Mutex<Option<crate::pocket::PocketWorker>>,
}

#[derive(Default)]
struct SpeechState {
    cancelled: VecDeque<(SpeechKind, u64)>,
    active: Vec<((SpeechKind, u64), Arc<AtomicBool>)>,
}

struct SpeechRequest<'a> {
    shared: &'a SpeechShared,
    flag: Arc<AtomicBool>,
}

impl SpeechRequest<'_> {
    fn cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }
}

impl Drop for SpeechRequest<'_> {
    fn drop(&mut self) {
        self.shared
            .state
            .lock()
            .unwrap()
            .active
            .retain(|(_, flag)| !Arc::ptr_eq(flag, &self.flag));
    }
}

impl SpeechShared {
    pub(crate) fn moonshine_ready(&self) -> io::Result<()> {
        let mut loaded = self
            .moonshine
            .lock()
            .map_err(|_| io::Error::other("Moonshine worker poisoned"))?;
        if loaded.is_none() {
            *loaded = Some(crate::moonshine::Moonshine::load(
                &crate::moonshine::Moonshine::package_root()?,
            )?);
        }
        Ok(())
    }

    fn transcribe_managed(&self, wav: &[u8]) -> io::Result<String> {
        self.moonshine_ready()?;
        let mut loaded = self
            .moonshine
            .lock()
            .map_err(|_| io::Error::other("Moonshine worker poisoned"))?;
        loaded.as_mut().unwrap().transcribe(wav)
    }

    pub(crate) fn pocket_ready(&self) -> io::Result<()> {
        let mut loaded = self
            .pocket
            .lock()
            .map_err(|_| io::Error::other("Pocket worker poisoned"))?;
        if loaded.is_none() {
            *loaded = Some(crate::pocket::PocketWorker::start(
                &crate::pocket::PocketWorker::package_root()?,
            )?);
        }
        Ok(())
    }

    fn synthesize_managed(
        &self,
        turn_id: u64,
        phrase_id: u32,
        text: &str,
        voice: &str,
        cancelled: &AtomicBool,
    ) -> io::Result<Vec<u8>> {
        self.pocket_ready()?;
        let mut loaded = self
            .pocket
            .lock()
            .map_err(|_| io::Error::other("Pocket worker poisoned"))?;
        let result = loaded
            .as_mut()
            .unwrap()
            .synthesize(turn_id, phrase_id, text, voice, cancelled);
        if result.is_err() {
            *loaded = None;
        }
        result
    }

    pub(crate) fn cancel(&self, kind: SpeechKind, id: u64) {
        let mut state = self.state.lock().unwrap();
        let key = (kind, id);
        for (active_key, flag) in &state.active {
            if *active_key == key {
                flag.store(true, Ordering::Release);
            }
        }
        if !state.cancelled.contains(&key) {
            state.cancelled.push_back(key);
            if state.cancelled.len() > CANCEL_HISTORY {
                state.cancelled.pop_front();
            }
        }
    }

    fn register(&self, kind: SpeechKind, id: u64) -> SpeechRequest<'_> {
        let key = (kind, id);
        let mut state = self.state.lock().unwrap();
        let flag = Arc::new(AtomicBool::new(state.cancelled.contains(&key)));
        state.active.push((key, flag.clone()));
        SpeechRequest { shared: self, flag }
    }
}

fn speech_error(kind: SpeechKind, id: u64, error: impl std::fmt::Display) -> Response {
    Response::SpeechError {
        kind,
        id,
        message: error.to_string(),
    }
}

fn stopped(kind: SpeechKind, id: u64) -> Response {
    speech_error(kind, id, "Speech request cancelled")
}

pub(crate) fn serve_transcribe(
    stream: &mut UnixStream,
    config: &VoiceConfig,
    shared: &SpeechShared,
    utterance_id: u64,
    wav_bytes: u32,
) -> io::Result<()> {
    let kind = SpeechKind::Transcription;
    if utterance_id == 0 || wav_bytes < 44 || wav_bytes as usize > MAX_WAV_BYTES {
        return write_frame(
            stream,
            &speech_error(kind, utterance_id, "Invalid WAV length or ID"),
        );
    }
    let request = shared.register(kind, utterance_id);
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut wav = vec![0; wav_bytes as usize];
    if let Err(error) = stream.read_exact(&mut wav) {
        return write_frame(
            stream,
            &speech_error(
                kind,
                utterance_id,
                format!("Incomplete WAV transfer: {error}"),
            ),
        );
    }
    if request.cancelled() {
        return write_frame(stream, &stopped(kind, utterance_id));
    }
    let response = match if !config.enabled() {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Voice is disabled",
        ))
    } else if config.managed_stt() {
        shared.transcribe_managed(&wav)
    } else {
        config.transcribe(&wav)
    } {
        Ok(text) if !request.cancelled() => Response::SpeechTranscript { utterance_id, text },
        Ok(_) => stopped(kind, utterance_id),
        Err(error) => speech_error(kind, utterance_id, error),
    };
    write_frame(stream, &response)
}

pub(crate) fn serve_synthesize(
    stream: &mut UnixStream,
    config: &VoiceConfig,
    shared: &SpeechShared,
    turn_id: u64,
    phrase_id: u32,
    text: &str,
) -> io::Result<()> {
    let kind = SpeechKind::Synthesis;
    if turn_id == 0 || phrase_id == 0 {
        return write_frame(
            stream,
            &speech_error(kind, turn_id, "Invalid speech turn or phrase ID"),
        );
    }
    let request = shared.register(kind, turn_id);
    let _guard = shared
        .synthesis
        .lock()
        .map_err(|_| io::Error::other("Speech queue poisoned"))?;
    if request.cancelled() {
        return write_frame(stream, &stopped(kind, turn_id));
    }
    let result = if config.managed_tts() {
        shared.synthesize_managed(turn_id, phrase_id, text, config.tts_voice(), &request.flag)
    } else {
        config.synthesize(text)
    };
    let wav = match result {
        Ok(wav) if !request.cancelled() => wav,
        Ok(_) => return write_frame(stream, &stopped(kind, turn_id)),
        Err(_) if request.cancelled() => return write_frame(stream, &stopped(kind, turn_id)),
        Err(error) => return write_frame(stream, &speech_error(kind, turn_id, error)),
    };
    if wav.len() > MAX_TTS_BYTES {
        return write_frame(
            stream,
            &speech_error(kind, turn_id, "Synthesized WAV exceeds limit"),
        );
    }
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    write_frame(
        stream,
        &Response::SpeechAudio {
            turn_id,
            phrase_id,
            wav_bytes: wav.len() as u32,
        },
    )?;
    stream.write_all(&wav)
}

fn write_frame(stream: &mut UnixStream, response: &Response) -> io::Result<()> {
    let encoded = serde_json::to_vec(response).map_err(io::Error::other)?;
    if encoded.len() + 1 > FRAME_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Speech response exceeds frame limit",
        ));
    }
    stream.write_all(&encoded)?;
    stream.write_all(b"\n")
}

fn read_frame(stream: &UnixStream) -> io::Result<Response> {
    let mut line = Vec::new();
    BufReader::with_capacity(1, stream)
        .take((FRAME_LIMIT + 1) as u64)
        .read_until(b'\n', &mut line)?;
    if !line.ends_with(b"\n") || line.len() > FRAME_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Incomplete or oversized speech response",
        ));
    }
    serde_json::from_slice(&line).map_err(io::Error::other)
}

fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    let mut credentials = std::mem::MaybeUninit::<libc::ucred>::uninit();
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let ok = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            credentials.as_mut_ptr().cast(),
            &mut length,
        ) == 0
    };
    if !ok || length as usize != std::mem::size_of::<libc::ucred>() {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { credentials.assume_init().uid })
}

fn connect_at(path: &Path) -> io::Result<UnixStream> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "Speech socket has no parent")
    })?;
    let dir = fs::symlink_metadata(parent)?;
    let socket = fs::symlink_metadata(path)?;
    let uid = unsafe { libc::geteuid() };
    if !dir.file_type().is_dir()
        || dir.uid() != uid
        || dir.permissions().mode() & 0o077 != 0
        || !socket.file_type().is_socket()
        || socket.uid() != uid
        || socket.permissions().mode() & 0o077 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Speech socket ownership or permissions are unsafe",
        ));
    }
    let stream = UnixStream::connect(path)?;
    if peer_uid(&stream)? != uid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Speech daemon UID differs",
        ));
    }
    // At most eight daemon workers can queue behind serialized synthesis.
    stream.set_read_timeout(Some(Duration::from_secs(540)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    Ok(stream)
}

fn send_header(stream: &mut UnixStream, request: &Request) -> io::Result<()> {
    let encoded = serde_json::to_vec(request).map_err(io::Error::other)?;
    if encoded.len() + 1 > FRAME_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Speech request exceeds frame limit",
        ));
    }
    stream.write_all(&encoded)?;
    stream.write_all(b"\n")
}

fn response_error(response: Response, kind: SpeechKind, id: u64) -> io::Result<String> {
    match response {
        Response::SpeechError {
            kind: response_kind,
            id: response_id,
            message,
        } if response_kind == kind && response_id == id => Ok(message),
        Response::Error { message } => Ok(message),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Wrong or stale speech response",
        )),
    }
}

fn speech_failure(response: Response, kind: SpeechKind, id: u64) -> io::Error {
    match response_error(response, kind, id) {
        Ok(message) => io::Error::other(message),
        Err(error) => error,
    }
}

pub(crate) fn transcribe(utterance_id: u64, wav: &[u8]) -> io::Result<String> {
    transcribe_at(&socket_path()?, utterance_id, wav)
}

pub(crate) fn transcribe_at(path: &Path, utterance_id: u64, wav: &[u8]) -> io::Result<String> {
    if utterance_id == 0 || wav.len() > MAX_WAV_BYTES || wav.len() < 44 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid WAV length or ID",
        ));
    }
    validate_wav(wav, MAX_WAV_BYTES)?;
    let mut stream = connect_at(path)?;
    send_header(
        &mut stream,
        &Request::SpeechTranscribe {
            utterance_id,
            wav_bytes: wav.len() as u32,
        },
    )?;
    stream.write_all(wav)?;
    // A stuck native call must not hold a captured utterance indefinitely in the client.
    stream.set_read_timeout(Some(Duration::from_secs(35)))?;
    match read_frame(&stream)? {
        Response::SpeechTranscript {
            utterance_id: returned,
            text,
        } if returned == utterance_id && !text.is_empty() && text.len() <= 4096 => Ok(text),
        other => Err(speech_failure(
            other,
            SpeechKind::Transcription,
            utterance_id,
        )),
    }
}

pub(crate) fn synthesize(turn_id: u64, phrase_id: u32, text: &str) -> io::Result<Vec<u8>> {
    synthesize_at(&socket_path()?, turn_id, phrase_id, text)
}

pub(crate) fn synthesize_at(
    path: &Path,
    turn_id: u64,
    phrase_id: u32,
    text: &str,
) -> io::Result<Vec<u8>> {
    if turn_id == 0
        || phrase_id == 0
        || text.len() > 6000
        || text.chars().count() > 2000
        || text.trim().is_empty()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid speech text or identity",
        ));
    }
    let mut stream = connect_at(path)?;
    send_header(
        &mut stream,
        &Request::SpeechSynthesize {
            turn_id,
            phrase_id,
            text: text.to_owned(),
        },
    )?;
    match read_frame(&stream)? {
        Response::SpeechAudio {
            turn_id: returned,
            phrase_id: returned_phrase,
            wav_bytes,
        } if returned == turn_id
            && returned_phrase == phrase_id
            && wav_bytes >= 44
            && wav_bytes as usize <= MAX_TTS_BYTES =>
        {
            let mut wav = vec![0; wav_bytes as usize];
            stream.read_exact(&mut wav)?;
            validate_wav(&wav, MAX_TTS_BYTES)?;
            Ok(wav)
        }
        other => Err(speech_failure(other, SpeechKind::Synthesis, turn_id)),
    }
}

pub(crate) fn cancel(kind: SpeechKind, id: u64) -> io::Result<()> {
    let mut stream = connect_at(&socket_path()?)?;
    send_header(&mut stream, &Request::SpeechCancel { kind, id })?;
    match read_frame(&stream)? {
        Response::SpeechCancelled {
            kind: returned_kind,
            id: returned_id,
        } if returned_kind == kind && returned_id == id => Ok(()),
        other => Err(speech_failure(other, kind, id)),
    }
}
