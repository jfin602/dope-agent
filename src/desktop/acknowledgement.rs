use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

pub(super) const TEXT: &str = "Got it. I'm working on that.";
const DELAY: Duration = Duration::from_secs(2);

// A cue owns a separate speech ID: cancelling it must not cancel answer synthesis.
pub(super) struct Acknowledgement {
    id: u64,
    deadline: Instant,
    announced: AtomicBool,
    spoken: AtomicBool,
    stopped: Arc<AtomicBool>,
}

impl Acknowledgement {
    pub(super) fn new(id: u64) -> Self {
        Self {
            id,
            deadline: Instant::now() + DELAY,
            announced: AtomicBool::new(false),
            spoken: AtomicBool::new(false),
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

    pub(super) fn speak(&self, output: &str) -> io::Result<()> {
        self.speak_with(
            |id, text| crate::speech_ipc::synthesize(id, 1, text),
            |wav, stopped| crate::voice_playback::play(wav, output, stopped),
        )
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
        if !self.announced.load(Ordering::Acquire)
            || self.stopped.load(Ordering::Acquire)
            || self.spoken.swap(true, Ordering::AcqRel)
        {
            return Ok(());
        }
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

    fn due(id: u64) -> Acknowledgement {
        let ack = Acknowledgement::new(id);
        assert!(ack.announce(ack.deadline));
        ack
    }

    #[test]
    fn delayed_ack_fast_answer_and_invalidation_at_deadline_are_silent() {
        for reason in [
            "final", "phrase", "approval", "failure", "cancel", "hide", "replace", "shutdown",
        ] {
            let ack = Acknowledgement::new(1);
            assert!(!ack.announce(ack.deadline - Duration::from_nanos(1)));
            ack.speak_with(
                |_, _| panic!("Early synthesis: {reason}"),
                |_, _| panic!("Early playback"),
            )
            .unwrap();
            ack.stop_with(|id| assert_eq!(id, 1));
            assert!(!ack.announce(ack.deadline));
            assert!(!ack.announce(ack.deadline + DELAY));
            ack.speak_with(
                |_, _| panic!("Invalidated synthesis: {reason}"),
                |_, _| panic!("Invalidated playback"),
            )
            .unwrap();
        }
    }

    #[test]
    fn delayed_ack_slow_answer_announces_and_speaks_exactly_once() {
        use std::cell::Cell;
        let ack = Acknowledgement::new(2);
        assert!(ack.announce(ack.deadline));
        assert!(!ack.announce(ack.deadline));
        let syntheses = Cell::new(0);
        let playbacks = Cell::new(0);
        for _ in 0..2 {
            ack.speak_with(
                |_, text| {
                    assert_eq!(text, TEXT);
                    syntheses.set(syntheses.get() + 1);
                    Ok(vec![1])
                },
                |_, _| {
                    playbacks.set(playbacks.get() + 1);
                    Ok(())
                },
            )
            .unwrap();
        }
        assert_eq!((syntheses.get(), playbacks.get()), (1, 1));
    }

    #[test]
    fn delayed_ack_answer_wins_over_an_already_queued_cue() {
        let ack = due(3);
        ack.stop_with(|id| assert_eq!(id, 3));
        ack.speak_with(
            |_, _| panic!("Queued cue cannot precede ready answer"),
            |_, _| panic!("Late playback"),
        )
        .unwrap();
    }

    #[test]
    fn f2_quick_completion_and_late_synthesis_never_play_the_cue() {
        let ack = Acknowledgement::new(10);
        ack.stop_with(|id| assert_eq!(id, 10));
        ack.speak_with(
            |_, _| panic!("Already finished"),
            |_, _| panic!("Stale cue"),
        )
        .unwrap();
        let ack = due(12);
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
        let ack = due(20);
        assert!(
            ack.speak_with(
                |_, _| Err(io::Error::other("TTS unavailable")),
                |_, _| panic!("No audio on synthesis failure"),
            )
            .is_err()
        );
        let next = due(22);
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
        let ack = Arc::new(due(30));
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
        let ack = due(40);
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
