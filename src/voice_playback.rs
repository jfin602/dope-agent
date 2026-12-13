//! Bounded playback of the verified Pocket PCM WAV format through PipeWire/PulseAudio.

use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const MAX_WAV: usize = 6_000_000;
const RATE: u32 = 24_000;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn pocket_pcm(wav: &[u8]) -> io::Result<&[u8]> {
    if wav.len() < 44 || wav.len() > MAX_WAV || &wav[..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err(invalid("Invalid or oversized Pocket WAV"));
    }
    let riff_size = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
    if riff_size.checked_add(8) != Some(wav.len()) {
        return Err(invalid("Pocket WAV length mismatch"));
    }
    let mut offset = 12;
    let mut format = None;
    let mut data = None;
    while offset + 8 <= wav.len() {
        let size = u32::from_le_bytes(wav[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let start = offset + 8;
        let end = start
            .checked_add(size)
            .ok_or_else(|| invalid("Invalid Pocket WAV chunk size"))?;
        if end > wav.len() {
            return Err(invalid("Truncated Pocket WAV chunk"));
        }
        match &wav[offset..offset + 4] {
            b"fmt " if size >= 16 => {
                let encoding = u16::from_le_bytes(wav[start..start + 2].try_into().unwrap());
                let channels = u16::from_le_bytes(wav[start + 2..start + 4].try_into().unwrap());
                let rate = u32::from_le_bytes(wav[start + 4..start + 8].try_into().unwrap());
                let byte_rate = u32::from_le_bytes(wav[start + 8..start + 12].try_into().unwrap());
                let block_align =
                    u16::from_le_bytes(wav[start + 12..start + 14].try_into().unwrap());
                let bits = u16::from_le_bytes(wav[start + 14..start + 16].try_into().unwrap());
                format = Some((encoding, channels, rate, byte_rate, block_align, bits));
            }
            b"data" if data.is_none() => data = Some(&wav[start..end]),
            _ => {}
        }
        offset = end + size % 2;
    }
    if offset != wav.len()
        || format != Some((1, 1, RATE, RATE * 2, 2, 16))
        || data.is_none_or(|pcm: &[u8]| pcm.is_empty() || !pcm.len().is_multiple_of(2))
    {
        return Err(invalid(
            "Unsupported Pocket WAV; expected mono 24 kHz PCM16",
        ));
    }
    Ok(data.unwrap())
}

pub(crate) fn play(wav: &[u8], output: &str, cancelled: Arc<AtomicBool>) -> io::Result<()> {
    let pcm = pocket_pcm(wav)?.to_vec();
    if cancelled.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Playback stopped",
        ));
    }
    crate::voice_capture::validate_device(output, "sinks")?;
    let device = if output == "default" {
        "@DEFAULT_SINK@"
    } else {
        output
    };
    let mut child = Command::new("/usr/bin/pacat")
        .args([
            "--playback",
            "--raw",
            "--rate=24000",
            "--format=s16le",
            "--channels=1",
        ])
        .arg(format!("--device={device}"))
        .arg("--client-name=dope-agent")
        .arg("--stream-name=voice-answer")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = match child.stdin.take() {
        Some(stdin) => stdin,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("Playback pipe unavailable"));
        }
    };
    let writer = thread::Builder::new()
        .name("voice-playback-write".into())
        .spawn(move || stdin.write_all(&pcm));
    let writer = match writer {
        Ok(writer) => writer,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let deadline = Instant::now() + Duration::from_secs(130);
    let outcome = loop {
        if cancelled.load(Ordering::Acquire) {
            break Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Playback stopped",
            ));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                break if status.success() {
                    Ok(())
                } else {
                    Err(io::Error::other(format!("Playback exited: {status}")))
                };
            }
            Ok(None) => {}
            Err(error) => break Err(error),
        }
        if Instant::now() >= deadline {
            break Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Playback timed out",
            ));
        }
        thread::sleep(Duration::from_millis(20));
    };
    if outcome.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    let written = writer
        .join()
        .map_err(|_| io::Error::other("Playback writer failed"))?;
    outcome.and(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(pcm: &[u8]) -> Vec<u8> {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&RATE.to_le_bytes());
        wav.extend_from_slice(&(RATE * 2).to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(pcm);
        wav
    }

    #[test]
    fn accepts_only_verified_pocket_pcm() {
        let sample = wav(&[0, 0, 1, 0]);
        assert_eq!(pocket_pcm(&sample).unwrap(), &[0, 0, 1, 0]);
        let mut wrong_rate = sample.clone();
        wrong_rate[24..28].copy_from_slice(&16_000_u32.to_le_bytes());
        assert!(pocket_pcm(&wrong_rate).is_err());
        let mut truncated = sample.clone();
        truncated.pop();
        assert!(pocket_pcm(&truncated).is_err());
        assert!(pocket_pcm(&wav(&[])).is_err());
    }

    #[test]
    fn stopped_playback_never_opens_the_audio_device() {
        let cancelled = Arc::new(AtomicBool::new(true));
        let error = play(&wav(&[0, 0]), "default", cancelled).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }
}
