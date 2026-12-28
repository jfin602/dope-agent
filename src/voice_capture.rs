//! Explicit, bounded PulseAudio capture on the supported Mint/PipeWire desktop.

use crate::voice_audio::{Audio, Timing};
use std::io;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const RATE: u32 = 16_000;
const MAX_PCM: usize = 30 * RATE as usize * 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Idle,
    Starting,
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
        if matches!(
            self.phase,
            Phase::Starting | Phase::Listening | Phase::Transcribing
        ) {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        self.phase = Phase::Starting;
        Some(self.generation)
    }
    pub(crate) fn ready(&mut self, id: u64) -> bool {
        if !self.is(id, Phase::Starting) {
            return false;
        }
        self.phase = Phase::Listening;
        true
    }
    pub(crate) fn release(&mut self, id: u64) -> bool {
        if self.generation != id || !matches!(self.phase, Phase::Starting | Phase::Listening) {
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
        if self.generation != id
            || !matches!(
                self.phase,
                Phase::Starting | Phase::Listening | Phase::Transcribing
            )
        {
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

#[derive(Clone, Copy)]
pub(crate) enum CaptureEvent {
    Ready,
    Finished,
}

#[derive(Default)]
struct Control {
    released: Option<i128>,
    cancelled: bool,
}

pub(crate) struct Capture {
    control: Arc<Mutex<Control>>,
    worker: Option<JoinHandle<io::Result<Vec<u8>>>>,
}

#[derive(Clone)]
pub(crate) struct ReleaseLatch(Arc<Mutex<Control>>);
impl ReleaseLatch {
    pub(crate) fn release(&self) {
        self.0.lock().unwrap().released.get_or_insert(now_usec());
    }
}

impl Capture {
    pub(crate) fn start(
        input: &str,
        output: &str,
        notify: impl Fn(CaptureEvent) + Send + 'static,
    ) -> io::Result<Self> {
        let input = if input == "default" {
            "@DEFAULT_SOURCE@"
        } else {
            input
        }
        .to_owned();
        let output = if output == "default" {
            "@DEFAULT_SINK@"
        } else {
            output
        }
        .to_owned();
        let control = Arc::new(Mutex::new(Control::default()));
        let worker_control = control.clone();
        let worker = thread::Builder::new()
            .name("voice-capture".into())
            .spawn(move || {
                let result = capture(&input, &output, &worker_control, &notify);
                notify(CaptureEvent::Finished);
                result
            })?;
        Ok(Self {
            control,
            worker: Some(worker),
        })
    }

    // Latch on the UI edge, before scheduling the transcription worker.
    pub(crate) fn release(&self) {
        self.latch().release();
    }
    pub(crate) fn latch(&self) -> ReleaseLatch {
        ReleaseLatch(self.control.clone())
    }

    pub(crate) fn stop(mut self) -> io::Result<Vec<u8>> {
        self.release();
        self.worker
            .take()
            .unwrap()
            .join()
            .map_err(|_| io::Error::other("Capture worker failed"))?
    }

    pub(crate) fn cancel(self) {
        self.control.lock().unwrap().cancelled = true;
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.control.lock().unwrap().cancelled = true;
            let _ = worker.join();
        }
    }
}

fn now_usec() -> i128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as i128
}
fn interrupted() -> io::Error {
    io::Error::new(
        io::ErrorKind::Interrupted,
        "Capture stopped before the start cue finished",
    )
}

// Boundaries are sample positions, not pipe receipt times. Keep the sample straddling
// each edge; never remove an arbitrary pre/post roll that could contain speech.
#[derive(Debug)]
struct Interval {
    start: usize,
    end: Option<usize>,
}
impl Interval {
    fn new(timing: Timing, cue_end: i128) -> io::Result<Self> {
        let byte = timing.byte_at(cue_end);
        if byte < 0 {
            return Err(io::Error::other("Invalid capture start timing"));
        }
        Ok(Self {
            start: byte as usize & !1,
            end: None,
        })
    }
    fn release(&mut self, timing: Timing, released: i128) -> io::Result<()> {
        if self.end.is_some() {
            return Ok(());
        }
        let byte = timing.byte_at(released);
        if byte < self.start as i128 {
            return Err(interrupted());
        }
        self.end = Some((timing.last_sample_end_at(released) as usize).min(self.start + MAX_PCM));
        Ok(())
    }
    fn finish(&self, pcm: &[u8]) -> Option<io::Result<Vec<u8>>> {
        let end = self.end?;
        (pcm.len() >= end).then(|| pcm_to_wav(&pcm[self.start..end]))
    }
}

fn cue_boundary(
    captured: usize,
    written: usize,
    record: Option<Timing>,
    play: Option<Timing>,
    now: i128,
) -> io::Result<Option<(i128, Interval)>> {
    if captured == 0 || written < 3_200 {
        return Ok(None);
    }
    let (Some(record), Some(play)) = (record, play) else {
        return Ok(None);
    };
    let end = play.time_at(written as i128);
    if end <= now {
        return Err(io::Error::other("Start cue timing expired"));
    }
    Ok(Some((end, Interval::new(record, end)?)))
}

fn capture(
    input: &str,
    output: &str,
    control: &Mutex<Control>,
    notify: &impl Fn(CaptureEvent),
) -> io::Result<Vec<u8>> {
    let setup = Instant::now();
    let mut audio = Audio::new(input, output)?;
    let mut pcm = Vec::new();
    let mut cue_end = None;
    let mut interval = None;
    let mut announced = false;
    let mut draining = None;
    loop {
        let now = now_usec();
        let released = {
            let control = control.lock().unwrap();
            if control.cancelled {
                return Err(interrupted());
            }
            control.released
        };
        if released.is_some_and(|release| cue_end.is_none_or(|end| release < end)) {
            return Err(interrupted());
        }
        if cue_end.is_none_or(|end| now < end) && setup.elapsed() >= Duration::from_secs(5) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Microphone/start cue setup timed out",
            ));
        }
        audio.tick()?;
        audio.read(&mut pcm, 38 * RATE as usize * 2)?;
        if cue_end.is_none() {
            audio.feed_cue()?;
            if let Some((end, start)) = cue_boundary(
                pcm.len(),
                audio.written,
                audio.timing(true),
                audio.timing(false),
                now,
            )? {
                interval = Some(start);
                cue_end = Some(end);
            }
        }
        if let (Some(cue_end), Some(interval)) = (cue_end, interval.as_mut()) {
            if now >= cue_end && !announced {
                announced = true;
                notify(CaptureEvent::Ready);
            }
            let release =
                released.or_else(|| (now >= cue_end + 30_000_000).then_some(cue_end + 30_000_000));
            if let Some(release) = release {
                let deadline = draining.get_or_insert_with(Instant::now);
                // A fresh server snapshot maps the release edge through device buffering.
                if let Some(timing) = audio.timing(true)
                    && timing.stamp >= release
                {
                    interval.release(timing, release)?;
                }
                if let Some(result) = interval.finish(&pcm) {
                    return result;
                }
                if deadline.elapsed() >= Duration::from_secs(3) {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "Microphone did not deliver the complete release boundary",
                    ));
                }
            }
        }
        thread::sleep(Duration::from_millis(2));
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
        assert!(state.ready(first));
        assert!(!state.ready(first));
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
        assert!(state.is(first, Phase::Starting));
        assert!(state.release(first));
        assert!(!state.ready(first));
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
        assert!(!state.ready(third));
        assert!(state.is(state.generation, Phase::Idle));
    }

    #[test]
    fn audible_cue_and_release_keep_both_boundary_samples() {
        // Four bytes of setup/cue, then preserve the sample crossing release.
        let timing = Timing {
            stamp: 1_000_000,
            position: 0,
        };
        let mut interval = Interval::new(timing, 1_000_125).unwrap();
        assert_eq!(interval.start, 4);
        let pcm = [0, 0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0];
        assert!(interval.finish(&pcm).is_none());
        interval.release(timing, 1_000_313).unwrap();
        let wav = interval.finish(&pcm).unwrap().unwrap();
        assert_eq!(&wav[44..], &[2, 0, 3, 0, 4, 0, 5, 0]);
        assert_eq!(interval.end, Some(12));
    }

    #[test]
    fn very_short_hold_and_delayed_audio_are_not_discarded() {
        let timing = Timing {
            stamp: 0,
            position: 0,
        };
        let mut interval = Interval::new(timing, 63).unwrap();
        interval.release(timing, 64).unwrap();
        assert!(interval.finish(&[0, 0]).is_none());
        assert_eq!(
            &interval.finish(&[0, 0, 9, 0]).unwrap().unwrap()[44..],
            &[9, 0]
        );
        let mut early = Interval::new(timing, 125).unwrap();
        assert!(early.release(timing, 100).is_err());
    }

    #[test]
    fn first_release_edge_wins_and_thirty_second_limit_is_bounded() {
        let control = Arc::new(Mutex::new(Control::default()));
        let latch = ReleaseLatch(control.clone());
        latch.release();
        let first = control.lock().unwrap().released;
        latch.release();
        assert_eq!(control.lock().unwrap().released, first);

        let timing = Timing {
            stamp: 0,
            position: 0,
        };
        let mut interval = Interval::new(timing, 0).unwrap();
        interval.release(timing, 31_000_000).unwrap();
        assert_eq!(interval.end, Some(MAX_PCM));
        assert!(interval.finish(&vec![0; MAX_PCM - 2]).is_none());
        assert_eq!(
            interval.finish(&vec![0; MAX_PCM]).unwrap().unwrap().len(),
            MAX_PCM + 44
        );
    }

    #[test]
    fn cue_cannot_end_before_microphone_data_and_playback_timing() {
        let record = Timing {
            stamp: 0,
            position: 0,
        };
        let play = Timing {
            stamp: 0,
            position: 0,
        };
        assert!(
            cue_boundary(0, 3_200, Some(record), Some(play), 50_000)
                .unwrap()
                .is_none()
        );
        assert!(
            cue_boundary(640, 640, Some(record), Some(play), 50_000)
                .unwrap()
                .is_none()
        );
        assert!(
            cue_boundary(640, 3_200, Some(record), None, 50_000)
                .unwrap()
                .is_none()
        );
        let (end, interval) = cue_boundary(640, 3_200, Some(record), Some(play), 50_000)
            .unwrap()
            .unwrap();
        assert_eq!(end, 100_000);
        assert_eq!(interval.start, 3_200);
        assert!(cue_boundary(640, 3_200, Some(record), Some(play), 100_000).is_err());
    }
}
