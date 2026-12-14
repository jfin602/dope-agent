//! Explicit, bounded PulseAudio capture on the supported Mint/PipeWire desktop.

use std::io::{self, Read};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::{self, JoinHandle};

const RATE: u32 = 16_000;
const MAX_PCM: usize = 30 * RATE as usize * 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Idle,
    Listening,
    Transcribing,
    Preview,
    Error,
}

pub(crate) struct VoiceState {
    generation: u64,
    phase: Phase,
}

impl VoiceState {
    pub(crate) fn new() -> Self {
        Self {
            generation: (std::process::id() as u64) << 32,
            phase: Phase::Idle,
        }
    }
    pub(crate) fn is(&self, id: u64, phase: Phase) -> bool {
        self.generation == id && self.phase == phase
    }
    pub(crate) fn has_newer_capture(&self, id: u64) -> bool {
        self.generation != id && self.phase != Phase::Idle
    }
    pub(crate) fn current_transcription(&self) -> Option<u64> {
        (self.phase == Phase::Transcribing).then_some(self.generation)
    }
    pub(crate) fn press(&mut self) -> Option<u64> {
        if matches!(self.phase, Phase::Listening | Phase::Transcribing) {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        self.phase = Phase::Listening;
        Some(self.generation)
    }
    pub(crate) fn release(&mut self, id: u64) -> bool {
        if self.generation != id || self.phase != Phase::Listening {
            return false;
        }
        self.phase = Phase::Transcribing;
        true
    }
    pub(crate) fn complete(&mut self, id: u64, success: bool) -> bool {
        if self.generation != id || self.phase != Phase::Transcribing {
            return false;
        }
        self.phase = if success {
            Phase::Preview
        } else {
            Phase::Error
        };
        true
    }
    pub(crate) fn fail(&mut self, id: u64) -> bool {
        if self.generation != id || !matches!(self.phase, Phase::Listening | Phase::Transcribing) {
            return false;
        }
        self.phase = Phase::Error;
        true
    }
    pub(crate) fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.phase = Phase::Idle;
    }
}

pub(crate) struct Capture {
    child: Child,
    reader: Option<JoinHandle<io::Result<Vec<u8>>>>,
}

impl Capture {
    pub(crate) fn start(device: &str) -> io::Result<Self> {
        validate_device(device, "sources")?;
        let source = if device == "default" {
            "@DEFAULT_SOURCE@"
        } else {
            device
        };
        let mut child = Command::new("/usr/bin/parec")
            .args([
                "--record",
                "--raw",
                "--rate=16000",
                "--format=s16le",
                "--channels=1",
            ])
            .arg(format!("--device={source}"))
            .arg("--client-name=dope-agent")
            .arg("--stream-name=push-to-talk")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("Capture pipe unavailable"))?;
        let reader = thread::Builder::new()
            .name("voice-capture-read".into())
            .spawn(move || read_pcm(stdout));
        let reader = match reader {
            Ok(reader) => reader,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        Ok(Self {
            child,
            reader: Some(reader),
        })
    }

    pub(crate) fn stop(mut self) -> io::Result<Vec<u8>> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let reader = self
            .reader
            .take()
            .ok_or_else(|| io::Error::other("Capture reader unavailable"))?;
        let pcm = reader
            .join()
            .map_err(|_| io::Error::other("Capture reader failed"))??;
        pcm_to_wav(&pcm)
    }

    pub(crate) fn cancel(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

pub(crate) fn validate_device(device: &str, kind: &str) -> io::Result<()> {
    if device == "default" {
        return Ok(());
    }
    let output = Command::new("/usr/bin/pactl")
        .args(["list", "short", kind])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "Could not inspect audio {kind}: {}",
            output.status
        )));
    }
    let listing = std::str::from_utf8(&output.stdout)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid audio device listing"))?;
    if listing
        .lines()
        .any(|line| line.split('\t').nth(1) == Some(device))
    {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Selected audio device is unavailable: {device}"),
        ))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn read_pcm(mut stdout: ChildStdout) -> io::Result<Vec<u8>> {
    let mut pcm = Vec::new();
    stdout
        .by_ref()
        .take((MAX_PCM + 1) as u64)
        .read_to_end(&mut pcm)?;
    if pcm.len() > MAX_PCM {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Capture exceeded 30 seconds",
        ));
    }
    Ok(pcm)
}

fn pcm_to_wav(pcm: &[u8]) -> io::Result<Vec<u8>> {
    let len = pcm.len() & !1;
    if len == 0 || len > MAX_PCM {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Empty or oversized microphone capture",
        ));
    }
    let mut wav = Vec::with_capacity(len + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(len as u32 + 36).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(len as u32).to_le_bytes());
    wav.extend_from_slice(&pcm[..len]);
    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_conversion_is_bounded_mono_16k_and_drops_partial_sample() {
        let wav = pcm_to_wav(&[0, 0, 1]).unwrap();
        assert_eq!(wav.len(), 46);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), RATE);
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 2);
        assert!(pcm_to_wav(&[]).is_err());
        assert!(pcm_to_wav(&vec![0; MAX_PCM + 2]).is_err());
    }

    #[test]
    fn state_rejects_double_release_and_late_results() {
        let mut state = VoiceState::new();
        let first = state.press().unwrap();
        assert!(state.press().is_none());
        assert!(state.release(first));
        assert!(!state.release(first));
        state.cancel();
        assert!(!state.complete(first, true));
        let second = state.press().unwrap();
        assert_ne!(first, second);
        assert!(state.release(second));
        assert!(state.complete(second, true));
        assert!(state.is(second, Phase::Preview));
    }

    #[test]
    fn rapid_release_and_error_allow_a_fresh_utterance() {
        let mut state = VoiceState::new();
        let first = state.press().unwrap();
        assert!(state.release(first));
        assert!(state.complete(first, false));
        assert!(state.is(first, Phase::Error));

        let second = state.press().unwrap();
        assert_ne!(first, second);
        assert!(!state.complete(first, true));
        assert!(state.fail(second));
        assert!(state.is(second, Phase::Error));

        let third = state.press().unwrap();
        state.cancel();
        assert!(!state.release(third));
        assert!(state.is(state.generation, Phase::Idle));
    }
}
