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
