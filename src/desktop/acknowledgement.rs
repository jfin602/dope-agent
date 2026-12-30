use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) const TEXT: &str = "Got it. I'm working on that.";

// A cue owns a separate speech ID: cancelling it must not cancel answer synthesis.
pub(super) struct Acknowledgement {
    id: u64,
    stopped: Arc<AtomicBool>,
}

impl Acknowledgement {
    pub(super) fn new(id: u64) -> Self {
        Self {
            id,
            stopped: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(super) fn remaining(&self) -> Duration {
        // Slint's timer clock truncates to milliseconds; never fire before our deadline.
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        Duration::from_millis(remaining.as_millis() as u64 + 2)
    }

    pub(super) fn announce(&self, now: Instant) -> bool {
        now >= self.deadline
            && !self.stopped.load(Ordering::Acquire)
            && !self.announced.swap(true, Ordering::AcqRel)
            && !self.stopped.load(Ordering::Acquire)
    }

    /// A qualified model thought takes this cue slot immediately, even before
    /// the two-second generic timer. Both cues can never be spoken.
    pub(super) fn announce_provisional(&self) -> bool {
        !self.stopped.load(Ordering::Acquire)
            && !self.announced.swap(true, Ordering::AcqRel)
            && !self.stopped.load(Ordering::Acquire)
    }

    pub(super) fn stop(&self) {
        self.stop_with(|id| {
            let _ = std::thread::Builder::new()
                .name("acknowledgement-cancel".into())
                .spawn(move || {
                    let _ = crate::speech_ipc::cancel(crate::protocol::SpeechKind::Synthesis, id);
                });
        });
    }

    fn stop_with(&self, cancel: impl FnOnce(u64)) {
        if !self.stopped.swap(true, Ordering::AcqRel) {
            cancel(self.id);
        }
    }

    pub(super) fn speak(&self, output: &str) {
        // Cue failure never poisons the answer queue or delays publishing the final text.
        let _ = self.speak_with(
            |id, text| crate::speech_ipc::synthesize(id, 1, text),
            |wav, stopped| crate::voice_playback::play(wav, output, stopped),
        );
    }

    pub(super) fn speak_text(&self, output: &str, text: &str) -> io::Result<()> {
        let started = self.deadline - DELAY;
        self.speak_with(
            |id, _| {
                let wav = crate::speech_ipc::synthesize(id, 1, text)?;
                tracing::debug!(
                    elapsed_ms = started.elapsed().as_millis(),
                    "Provisional audio ready"
                );
                Ok(wav)
            },
            |wav, stopped| crate::voice_playback::play(wav, output, stopped),
        )
    }

    fn speak_with(
        &self,
        synthesize: impl FnOnce(u64, &str) -> io::Result<Vec<u8>>,
        play: impl FnOnce(&[u8], Arc<AtomicBool>) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.stopped.load(Ordering::Acquire) {
            return Ok(());
        }
        let wav = synthesize(self.id, TEXT)?;
        if !self.stopped.load(Ordering::Acquire) {
            play(&wav, self.stopped.clone())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn f2_quick_completion_and_late_synthesis_never_play_the_cue() {
        let ack = Acknowledgement::new(10);
        ack.stop_with(|id| assert_eq!(id, 10));
        ack.speak_with(
            |_, _| panic!("Already finished"),
            |_, _| panic!("Stale cue"),
        )
        .unwrap();
        let ack = Acknowledgement::new(12);
        ack.speak_with(
            |id, text| {
                assert_eq!(id, 12);
                assert_eq!(text, TEXT);
                ack.stop_with(|id| assert_eq!(id, 12));
                Ok(vec![1])
            },
            |_, _| panic!("Synthesis completed after final answer"),
        )
        .unwrap();
    }

    #[test]
    fn f2_synthesis_failure_is_separate_from_the_answer() {
        let ack = Acknowledgement::new(20);
        assert!(
            ack.speak_with(
                |_, _| Err(io::Error::other("TTS unavailable")),
                |_, _| panic!("No audio on synthesis failure"),
            )
            .is_err()
        );
        let next = Acknowledgement::new(22);
        next.speak_with(
            |_, _| Ok(vec![1]),
            |_, stopped| {
                assert!(!stopped.load(Ordering::Acquire));
                Ok(())
            },
        )
        .unwrap();
    }

    #[test]
    fn final_stops_provisional_playback_and_keeps_answer_speech_id_free() {
        let cue = Arc::new(Acknowledgement::new(41));
        assert!(cue.announce_provisional());
        assert!(!cue.announce(cue.deadline));
        let (started, playing) = mpsc::channel();
        let worker_cue = Arc::clone(&cue);
        let worker = std::thread::spawn(move || {
            worker_cue
                .speak_with(
                    |id, _| {
                        assert_eq!(id, 41);
                        Ok(vec![1])
                    },
                    |_, stopped| {
                        started.send(()).unwrap();
                        while !stopped.load(Ordering::Acquire) {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Ok(())
                    },
                )
                .unwrap();
        });
        playing.recv_timeout(Duration::from_secs(1)).unwrap();
        let now = Instant::now();
        cue.stop_with(|id| assert_eq!(id, 41));
        worker.join().unwrap();
        assert!(now.elapsed() < Duration::from_millis(150));
        assert!(!cue.announce_provisional());
    }

    #[test]
    fn answer_queue_runs_after_provisional_is_stopped() {
        use super::super::{SpeechWork, drain_speech_queue};
        let cue = Arc::new(Acknowledgement::new(51));
        assert!(cue.announce_provisional());
        let (sender, receiver) = mpsc::sync_channel(2);
        let (playing, began) = mpsc::channel();
        let (answered, finished) = mpsc::channel();
        let worker_cue = Arc::clone(&cue);
        let worker = std::thread::spawn(move || {
            drain_speech_queue(receiver, &AtomicBool::new(false), |work, id| match work {
                SpeechWork::Provisional(_) => worker_cue.speak_with(
                    |speech_id, _| {
                        assert_eq!(speech_id, 51);
                        Ok(vec![1])
                    },
                    |_, stopped| {
                        playing.send(()).unwrap();
                        while !stopped.load(Ordering::Acquire) {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Ok(())
                    },
                ),
                SpeechWork::Answer(text) => {
                    assert_eq!((id, text.as_str()), (1, "Final answer."));
                    answered.send(()).unwrap();
                    Ok(())
                }
                SpeechWork::Acknowledge => panic!("Generic cue must not follow provisional"),
            })
            .unwrap();
        });
        sender
            .send(SpeechWork::Provisional("What would you try?".into()))
            .unwrap();
        began.recv_timeout(Duration::from_secs(1)).unwrap();
        sender
            .send(SpeechWork::Answer("Final answer.".into()))
            .unwrap();
        let now = Instant::now();
        cue.stop_with(|id| assert_eq!(id, 51));
        finished.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(now.elapsed() < Duration::from_millis(150));
        drop(sender);
        worker.join().unwrap();
    }

    #[test]
    fn f2_model_completion_does_not_wait_for_cue_and_stop_is_exact() {
        let ack = Arc::new(Acknowledgement::new(30));
        let worker_ack = ack.clone();
        let (started, observed) = mpsc::channel();
        let (finish, wait) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            worker_ack.speak_with(
                |_, _| {
                    started.send(()).unwrap();
                    wait.recv_timeout(std::time::Duration::from_secs(2))
                        .unwrap();
                    Ok(vec![1])
                },
                |_, _| panic!("Final answer superseded slow cue"),
            )
        });
        observed
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        let answer_cancelled = AtomicBool::new(false);
        ack.stop_with(|id| assert_eq!(id, 30));
        ack.stop_with(|_| panic!("Cancellation sent twice"));
        assert!(!answer_cancelled.load(Ordering::Acquire));
        finish.send(()).unwrap();
        worker.join().unwrap().unwrap();
    }

    #[test]
    fn f2_stop_during_playback_reaches_the_owned_token() {
        let ack = Acknowledgement::new(40);
        ack.speak_with(
            |_, _| Ok(vec![1]),
            |_, stopped| {
                assert!(!stopped.load(Ordering::Acquire));
                ack.stop_with(|id| assert_eq!(id, 40));
                assert!(stopped.load(Ordering::Acquire));
                Ok(())
            },
        )
        .unwrap();
    }
}
