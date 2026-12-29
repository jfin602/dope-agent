//! Bounded hints for future selected-window observation. This module has no
//! native event subscription: P6 may connect it only after storage consent and
//! owner controls exist. A hint never grants capture on its own.

use std::hash::{Hash, Hasher};
use std::io;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::inference::coordinator::{
    LaneState, ReasoningCoordinator, WorkKind, background_retry_delay,
};
use crate::observation::{ObservationLease, ObservationPolicy};
use crate::protocol::{ObservationPhase, ObservationScope};
use crate::screen_capture::{Frame, ScreenSource};

const MAX_EVENT_AGE: Duration = Duration::from_secs(2);
const MIN_CAPTURE_INTERVAL: Duration = Duration::from_secs(1);
const MAX_CAPTURE_UNIT: Duration = Duration::from_secs(1);
const MAX_DISPLAY_CAPTURE_UNIT: Duration = Duration::from_secs(5);
const MAX_RETRIES: u32 = 2;

/// A source revision identifies a meaningful change in the granted window.
/// The event carries no pixels, keystrokes, clipboard text, or model input.
#[derive(Clone)]
pub(crate) struct ObservationEvent {
    pub scope: ObservationScope,
    pub epoch: u64,
    pub revision: u64,
    pub observed_at: Instant,
}

struct Pending {
    event: ObservationEvent,
    epoch_signal: Arc<AtomicU64>,
    retries: u32,
    ready_at: Instant,
}

#[derive(Debug)]
pub(crate) enum CaptureOutcome {
    NoWork,
    DuplicatePixels,
    Captured(Box<CapturedEvent>),
}

/// The later worker must revalidate this exact grant and revision before it
/// sends pixels or commits any interpretation.
#[derive(Debug)]
pub(crate) struct CapturedEvent {
    pub frame: Frame,
    pub lease: ObservationLease,
    pub revision: u64,
}

/// At most one hint is queued because exactly one selected window can be
/// granted. A newer revision replaces an older hint for that same grant.
pub(crate) struct ObservationInbox {
    pending: Option<Pending>,
    last_revision: Option<(u64, u64)>,
    last_capture_at: Option<Instant>,
    last_pixels: Option<(u64, u64)>,
}

impl ObservationInbox {
    pub(crate) fn new() -> Self {
        Self {
            pending: None,
            last_revision: None,
            last_capture_at: None,
            last_pixels: None,
        }
    }

    pub(crate) fn queue_len(&mut self) -> usize {
        self.prune_stale();
        usize::from(self.pending.is_some())
    }

    fn prune_stale(&mut self) {
        if self.pending.as_ref().is_some_and(|pending| {
            pending.epoch_signal.load(Ordering::Acquire) != pending.event.epoch
        }) {
            self.pending = None;
        }
    }

    /// Failed interpretation has not produced a record. Its pixels may be
    /// offered again after the monitor's next bounded sample.
    pub(crate) fn retry_unstored(&mut self) {
        self.last_pixels = None;
    }

    /// Admission checks current policy and client visibility, then coalesces
    /// the hint. The capture path checks both again before touching pixels.
    pub(crate) fn offer(
        &mut self,
        policy: &Mutex<ObservationPolicy>,
        event: ObservationEvent,
        private: bool,
        check_visible: &mut dyn FnMut() -> io::Result<()>,
    ) -> io::Result<bool> {
        if private || event.revision == 0 || event.observed_at.elapsed() > MAX_EVENT_AGE {
            return Ok(false);
        }
        let mut state = policy
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?;
        match state.lease(&event.scope) {
            Ok(lease) if lease.epoch == event.epoch => (),
            _ => return Ok(false),
        }
        let epoch_signal = state.epoch_signal();
        drop(state);
        self.prune_stale();
        if check_visible().is_err() {
            self.consume(&event);
            Self::clear_frame(policy)?;
            self.pending = None;
            return Ok(false);
        }
        if self
            .last_revision
            .is_some_and(|(epoch, revision)| epoch == event.epoch && revision >= event.revision)
            || self.pending.as_ref().is_some_and(|pending| {
                pending.event.epoch == event.epoch && pending.event.revision >= event.revision
            })
        {
            return Ok(false);
        }
        self.pending = Some(Pending {
            event,
            epoch_signal,
            retries: 0,
            ready_at: Instant::now(),
        });
        Ok(true)
    }

    fn consume(&mut self, event: &ObservationEvent) {
        if !self
            .last_revision
            .is_some_and(|(epoch, revision)| epoch == event.epoch && revision >= event.revision)
        {
            self.last_revision = Some((event.epoch, event.revision));
        }
    }

    fn clear_frame(policy: &Mutex<ObservationPolicy>) -> io::Result<()> {
        policy
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?
            .clear_frame();
        Ok(())
    }

    /// One worker call consumes at most one hint and retains at most one frame
    /// in policy RAM. The callback must require an active client's visible
    /// status acknowledgement; P6 must supply the IPC peer check as well.
    pub(crate) fn capture_next(
        &mut self,
        policy: &Mutex<ObservationPolicy>,
        source: &dyn ScreenSource,
        coordinator: &ReasoningCoordinator,
        check_visible: &mut dyn FnMut() -> io::Result<()>,
        acknowledge: &mut dyn FnMut(ObservationPhase) -> io::Result<()>,
    ) -> io::Result<CaptureOutcome> {
        let limit =
            if self.pending.as_ref().is_some_and(|pending| {
                matches!(&pending.event.scope, ObservationScope::Display { .. })
            }) {
                MAX_DISPLAY_CAPTURE_UNIT
            } else {
                MAX_CAPTURE_UNIT
            };
        self.capture_with_limit(
            policy,
            source,
            coordinator,
            check_visible,
            acknowledge,
            limit,
        )
    }

    fn capture_with_limit(
        &mut self,
        policy: &Mutex<ObservationPolicy>,
        source: &dyn ScreenSource,
        coordinator: &ReasoningCoordinator,
        check_visible: &mut dyn FnMut() -> io::Result<()>,
        acknowledge: &mut dyn FnMut(ObservationPhase) -> io::Result<()>,
        max_capture_unit: Duration,
    ) -> io::Result<CaptureOutcome> {
        // Status access also purges an aged frame even when no event arrives.
        policy
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?
            .status()?;
        self.prune_stale();
        let Some(pending) = self.pending.as_ref() else {
            return Ok(CaptureOutcome::NoWork);
        };
        if pending.event.observed_at.elapsed() > MAX_EVENT_AGE {
            if let Some(pending) = self.pending.take() {
                self.consume(&pending.event);
            }
            return Ok(CaptureOutcome::NoWork);
        }
        if Instant::now() < pending.ready_at
            || self
                .last_capture_at
                .is_some_and(|last| last.elapsed() < MIN_CAPTURE_INTERVAL)
        {
            return Ok(CaptureOutcome::NoWork);
        }
        let lane = coordinator.status()?;
        if lane.lane != LaneState::Idle || lane.interactive_waiting > 0 {
            return Ok(CaptureOutcome::NoWork);
        }
        // A hidden or disconnected client cannot cause even a fake capture.
        if let Err(error) = check_visible() {
            if let Some(pending) = self.pending.take() {
                self.consume(&pending.event);
            }
            Self::clear_frame(policy)?;
            return Err(error);
        }
        let pending = self.pending.take().expect("pending was checked above");
        let event = pending.event;
        self.consume(&event);
        let lease = policy
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?
            .lease(&event.scope)?;
        if lease.epoch != event.epoch {
            return Ok(CaptureOutcome::NoWork);
        }
        let identity = match source.identify(lease.identity.id, &lease.excluded_apps) {
            Ok(identity) => identity,
            Err(error) => {
                Self::clear_frame(policy)?;
                return Err(error);
            }
        };
        if identity != lease.identity {
            Self::clear_frame(policy)?;
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Selected window identity changed before capture",
            ));
        }
        if let Err(error) = check_visible().and_then(|()| acknowledge(ObservationPhase::Capturing))
        {
            Self::clear_frame(policy)?;
            return Err(error);
        }
        if let Err(error) = check_visible() {
            Self::clear_frame(policy)?;
            let _ = acknowledge(ObservationPhase::Armed);
            return Err(error);
        }
        // Acquire atomically after the potentially slow status handshake.
        // An Ask arriving first wins; an Ask arriving after this lease waits
        // only for this bounded fake-source capture unit.
        let _unit = match coordinator.try_enter_background(WorkKind::Observation) {
            Ok(unit) => unit,
            Err(error) => {
                let _ = acknowledge(ObservationPhase::Armed);
                return Err(error);
            }
        };
        if event.observed_at.elapsed() > MAX_EVENT_AGE {
            let _ = acknowledge(ObservationPhase::Armed);
            return Ok(CaptureOutcome::NoWork);
        }
        if let Err(error) = check_visible() {
            Self::clear_frame(policy)?;
            let _ = acknowledge(ObservationPhase::Armed);
            return Err(error);
        }
        {
            let mut state = policy
                .lock()
                .map_err(|_| io::Error::other("Observation state unavailable"))?;
            state.validate(&lease)?;
            state.begin_capture(&event.scope, false)?;
        }
        let started = Instant::now();
        let result = source.capture(&lease.identity, &lease.excluded_apps);
        self.last_capture_at = Some(Instant::now());
        let result = if started.elapsed() > max_capture_unit {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Background capture unit exceeded its source budget",
            ))
        } else {
            result
        };
        let capture = policy
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?
            .finish_capture(&lease, result);
        match capture {
            Ok(_) => {
                let status = policy
                    .lock()
                    .map_err(|_| io::Error::other("Observation state unavailable"))?
                    .status()?;
                if status.epoch != event.epoch || status.phase != ObservationPhase::Armed {
                    let _ = acknowledge(status.phase);
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "Observation grant changed after capture",
                    ));
                }
                if check_visible().is_err() || acknowledge(ObservationPhase::Armed).is_err() {
                    policy
                        .lock()
                        .map_err(|_| io::Error::other("Observation state unavailable"))?
                        .discard_frame(&lease);
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "Capture status was not acknowledged after capture",
                    ));
                }
                policy
                    .lock()
                    .map_err(|_| io::Error::other("Observation state unavailable"))?
                    .validate(&lease)?;
                // Move the only raw frame out of policy RAM. P2 callers drop
                // it after fixture inspection; P6 will consume it in one
                // bounded observation unit. Only a digest remains for dedupe.
                let frame = policy
                    .lock()
                    .map_err(|_| io::Error::other("Observation state unavailable"))?
                    .take_for_send(&lease)?;
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                frame.bytes.hash(&mut hasher);
                let signature = (event.epoch, hasher.finish());
                if self.last_pixels == Some(signature) {
                    return Ok(CaptureOutcome::DuplicatePixels);
                }
                self.last_pixels = Some(signature);
                Ok(CaptureOutcome::Captured(Box::new(CapturedEvent {
                    frame,
                    lease,
                    revision: event.revision,
                })))
            }
            Err(error) => {
                let status = policy
                    .lock()
                    .map_err(|_| io::Error::other("Observation state unavailable"))?
                    .status()?;
                // Retry only a transient source I/O error. Policy, identity,
                // timeout and visibility failures never retry silently.
                if error.kind() == io::ErrorKind::Other
                    && status.epoch == event.epoch
                    && status.phase == ObservationPhase::Armed
                    && pending.retries < MAX_RETRIES
                {
                    self.pending = Some(Pending {
                        event,
                        epoch_signal: pending.epoch_signal,
                        retries: pending.retries + 1,
                        ready_at: Instant::now() + background_retry_delay(pending.retries),
                    });
                }
                let _ = acknowledge(status.phase);
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread;

    use crate::protocol::ObservationAction;
    use crate::screen_capture::{FixtureSource, Frame, WindowIdentity};

    struct FakeSource {
        captures: AtomicUsize,
        failures: AtomicUsize,
        replaced: AtomicBool,
        slow: Duration,
    }

    impl FakeSource {
        fn new() -> Self {
            Self {
                captures: AtomicUsize::new(0),
                failures: AtomicUsize::new(0),
                replaced: AtomicBool::new(false),
                slow: Duration::ZERO,
            }
        }
    }

    impl ScreenSource for FakeSource {
        fn identify(&self, id: u32, excluded: &[String]) -> io::Result<WindowIdentity> {
            let mut identity = FixtureSource.identify(id, excluded)?;
            if self.replaced.load(Ordering::Acquire) {
                identity.pid += 1;
            }
            Ok(identity)
        }

        fn capture(&self, baseline: &WindowIdentity, excluded: &[String]) -> io::Result<Frame> {
            self.captures.fetch_add(1, Ordering::AcqRel);
            if !self.slow.is_zero() {
                thread::sleep(self.slow);
            }
            if self
                .failures
                .try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                    (left > 0).then(|| left - 1)
                })
                .is_ok()
            {
                return Err(io::Error::other("fixture source temporarily failed"));
            }
            FixtureSource.capture(baseline, excluded)
        }
    }

    fn armed(excluded_apps: Vec<String>, seconds: u32) -> Mutex<ObservationPolicy> {
        let mut state = ObservationPolicy::new().unwrap();
        let epoch = state.status().unwrap().epoch;
        state
            .change(
                epoch,
                ObservationAction::Grant {
                    scope: ObservationScope::Window { id: 42 },
                    excluded_apps,
                    seconds,
                },
            )
            .unwrap();
        state.bind_window(FixtureSource::identity(42)).unwrap();
        Mutex::new(state)
    }

    fn event(policy: &Mutex<ObservationPolicy>, revision: u64) -> ObservationEvent {
        ObservationEvent {
            scope: ObservationScope::Window { id: 42 },
            epoch: policy.lock().unwrap().status().unwrap().epoch,
            revision,
            observed_at: Instant::now(),
        }
    }

    fn visible() -> io::Result<()> {
        Ok(())
    }

    fn acknowledged(_: ObservationPhase) -> io::Result<()> {
        Ok(())
    }

    fn process_usage() -> (Duration, i64) {
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
        // getrusage initializes the whole struct only on success.
        assert_eq!(
            unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) },
            0
        );
        let usage = unsafe { usage.assume_init() };
        let user_micros = usage.ru_utime.tv_sec * 1_000_000 + usage.ru_utime.tv_usec;
        let system_micros = usage.ru_stime.tv_sec * 1_000_000 + usage.ru_stime.tv_usec;
        (
            Duration::from_micros((user_micros + system_micros) as u64),
            usage.ru_maxrss,
        )
    }

    #[test]
    fn off_private_hidden_wrong_scope_pause_revoke_and_expiry_capture_nothing() {
        let source = FakeSource::new();
        let coordinator = ReasoningCoordinator::new();
        let off = Mutex::new(ObservationPolicy::new().unwrap());
        let mut inbox = ObservationInbox::new();
        assert!(
            !inbox
                .offer(&off, event(&off, 1), false, &mut visible)
                .unwrap()
        );
        let policy = armed(Vec::new(), 1);
        assert!(
            !inbox
                .offer(&policy, event(&policy, 1), true, &mut visible)
                .unwrap()
        );
        let mut wrong = event(&policy, 1);
        wrong.scope = ObservationScope::Window { id: 43 };
        assert!(!inbox.offer(&policy, wrong, false, &mut visible).unwrap());
        assert!(
            !inbox
                .offer(&policy, event(&policy, 1), false, &mut || {
                    Err(io::Error::new(io::ErrorKind::NotConnected, "hidden client"))
                })
                .unwrap()
        );
        let hint = event(&policy, 2);
        assert!(inbox.offer(&policy, hint, false, &mut visible).unwrap());
        let epoch = policy.lock().unwrap().status().unwrap().epoch;
        policy
            .lock()
            .unwrap()
            .change(epoch, ObservationAction::Pause)
            .unwrap();
        assert!(matches!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .unwrap(),
            CaptureOutcome::NoWork
        ));
        assert_eq!(source.captures.load(Ordering::Acquire), 0);
        let epoch = policy.lock().unwrap().status().unwrap().epoch;
        policy
            .lock()
            .unwrap()
            .change(epoch, ObservationAction::Resume)
            .unwrap();
        assert!(
            inbox
                .offer(&policy, event(&policy, 2), false, &mut visible)
                .unwrap()
        );
        let epoch = policy.lock().unwrap().status().unwrap().epoch;
        policy
            .lock()
            .unwrap()
            .change(epoch, ObservationAction::Revoke)
            .unwrap();
        assert!(matches!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .unwrap(),
            CaptureOutcome::NoWork
        ));
        assert_eq!(source.captures.load(Ordering::Acquire), 0);

        let expiring = armed(Vec::new(), 1);
        assert!(
            inbox
                .offer(&expiring, event(&expiring, 3), false, &mut visible)
                .unwrap()
        );
        thread::sleep(Duration::from_millis(1_010));
        assert!(matches!(
            inbox
                .capture_next(
                    &expiring,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .unwrap(),
            CaptureOutcome::NoWork
        ));
        assert_eq!(source.captures.load(Ordering::Acquire), 0);
    }

    #[test]
    fn storage_revoke_invalidates_queued_capture_without_source_work() {
        let policy = armed(Vec::new(), 30);
        let source = FakeSource::new();
        let coordinator = ReasoningCoordinator::new();
        let mut inbox = ObservationInbox::new();
        assert!(
            inbox
                .offer(&policy, event(&policy, 1), false, &mut visible)
                .unwrap()
        );
        {
            let mut state = policy.lock().unwrap();
            let epoch = state.status().unwrap().epoch;
            state
                .change(
                    epoch,
                    ObservationAction::StoreGrant {
                        scope: ObservationScope::Window { id: 42 },
                        seconds: 20,
                    },
                )
                .unwrap();
            let epoch = state.status().unwrap().epoch;
            state.change(epoch, ObservationAction::StoreRevoke).unwrap();
        }
        // Revocation makes the queue empty before a worker can run again.
        assert_eq!(inbox.queue_len(), 0);
        assert!(matches!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .unwrap(),
            CaptureOutcome::NoWork
        ));
        assert_eq!(inbox.queue_len(), 0);
        assert_eq!(source.captures.load(Ordering::Acquire), 0);
    }

    #[test]
    fn burst_coalesces_to_one_frame_and_duplicate_pixels_do_not_count_as_change() {
        let policy = armed(Vec::new(), 10);
        let source = FakeSource::new();
        let coordinator = ReasoningCoordinator::new();
        let mut inbox = ObservationInbox::new();
        let started = Instant::now();
        let (cpu_before, _) = process_usage();
        for revision in 1..=1_000 {
            assert!(
                inbox
                    .offer(&policy, event(&policy, revision), false, &mut visible)
                    .unwrap()
            );
        }
        assert_eq!(inbox.queue_len(), 1);
        assert_eq!(source.captures.load(Ordering::Acquire), 0);
        let mut phases = Vec::new();
        let first = inbox
            .capture_next(&policy, &source, &coordinator, &mut visible, &mut |phase| {
                phases.push(phase);
                Ok(())
            })
            .unwrap();
        let CaptureOutcome::Captured(captured) = first else {
            panic!("first meaningful event should yield one frame");
        };
        assert_eq!(captured.frame.bytes.len(), 16);
        assert_eq!(captured.revision, 1_000);
        assert_eq!(
            phases,
            [ObservationPhase::Capturing, ObservationPhase::Armed]
        );
        assert!(
            !inbox
                .offer(&policy, event(&policy, 1_000), false, &mut visible)
                .unwrap()
        );
        assert!(
            inbox
                .offer(&policy, event(&policy, 1_001), false, &mut visible)
                .unwrap()
        );
        assert!(matches!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .unwrap(),
            CaptureOutcome::NoWork
        ));
        inbox.last_capture_at = None; // Exercise duplicate comparison without wall-clock sleep.
        assert!(matches!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .unwrap(),
            CaptureOutcome::DuplicatePixels
        ));
        assert_eq!(source.captures.load(Ordering::Acquire), 2);
        assert_eq!(
            policy.lock().unwrap().status().unwrap().phase,
            ObservationPhase::Armed
        );
        assert_eq!(policy.lock().unwrap().frame_bytes_for_test(), None);
        let (cpu_after, peak_rss_kib) = process_usage();
        eprintln!(
            "P2 fixture: 1000 hint offers and 2 two-by-two captures in {:?} wall, {:?} process CPU; queue max 1; frame 16 bytes; policy retains 0 bytes; process peak RSS {} KiB",
            started.elapsed(),
            cpu_after.saturating_sub(cpu_before),
            peak_rss_kib
        );
    }

    #[test]
    fn failed_interpretation_can_retry_the_same_pixels() {
        let policy = armed(Vec::new(), 10);
        let source = FakeSource::new();
        let coordinator = ReasoningCoordinator::new();
        let mut inbox = ObservationInbox::new();
        for revision in 1..=2 {
            assert!(
                inbox
                    .offer(&policy, event(&policy, revision), false, &mut visible)
                    .unwrap()
            );
            inbox.last_capture_at = None;
            let result = inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged,
                )
                .unwrap();
            if revision == 1 {
                assert!(matches!(result, CaptureOutcome::Captured(_)));
            } else {
                assert!(matches!(result, CaptureOutcome::DuplicatePixels));
            }
        }
        inbox.retry_unstored();
        assert!(
            inbox
                .offer(&policy, event(&policy, 3), false, &mut visible)
                .unwrap()
        );
        inbox.last_capture_at = None;
        assert!(matches!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .unwrap(),
            CaptureOutcome::Captured(_)
        ));
    }

    #[test]
    fn replacement_exclusion_hidden_ack_and_interactive_lane_block_capture() {
        let policy = armed(Vec::new(), 10);
        let source = FakeSource::new();
        let coordinator = ReasoningCoordinator::new();
        let mut inbox = ObservationInbox::new();
        assert!(
            inbox
                .offer(&policy, event(&policy, 1), false, &mut visible)
                .unwrap()
        );
        let interactive = coordinator
            .enter(crate::inference::coordinator::WorkKind::Interactive, None)
            .unwrap();
        assert!(matches!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .unwrap(),
            CaptureOutcome::NoWork
        ));
        drop(interactive);
        source.replaced.store(true, Ordering::Release);
        assert!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .is_err()
        );
        assert_eq!(source.captures.load(Ordering::Acquire), 0);

        let excluded = armed(vec!["fixture.app".into()], 10);
        assert!(
            inbox
                .offer(&excluded, event(&excluded, 2), false, &mut visible)
                .unwrap()
        );
        assert!(
            inbox
                .capture_next(
                    &excluded,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .is_err()
        );
        assert_eq!(source.captures.load(Ordering::Acquire), 0);

        let policy = armed(Vec::new(), 10);
        assert!(
            inbox
                .offer(&policy, event(&policy, 3), false, &mut visible)
                .unwrap()
        );
        assert!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut || {
                        Err(io::Error::new(
                            io::ErrorKind::NotConnected,
                            "client disconnected",
                        ))
                    },
                    &mut acknowledged
                )
                .is_err()
        );
        assert_eq!(inbox.queue_len(), 0);
        assert_eq!(source.captures.load(Ordering::Acquire), 0);
        source.replaced.store(false, Ordering::Release);
        assert!(
            inbox
                .offer(&policy, event(&policy, 4), false, &mut visible)
                .unwrap()
        );
        assert!(
            inbox
                .capture_next(&policy, &source, &coordinator, &mut visible, &mut |_| {
                    Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "status not visible",
                    ))
                })
                .is_err()
        );
        assert_eq!(source.captures.load(Ordering::Acquire), 0);
    }

    #[test]
    fn slow_source_and_revocation_during_capture_purge_frames() {
        let policy = armed(Vec::new(), 10);
        let source = FakeSource {
            slow: Duration::from_millis(25),
            ..FakeSource::new()
        };
        let coordinator = ReasoningCoordinator::new();
        let mut inbox = ObservationInbox::new();
        assert!(
            inbox
                .offer(&policy, event(&policy, 1), false, &mut visible)
                .unwrap()
        );
        let error = inbox
            .capture_with_limit(
                &policy,
                &source,
                &coordinator,
                &mut visible,
                &mut acknowledged,
                Duration::from_millis(5),
            )
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(policy.lock().unwrap().frame_is_empty_for_test());

        let policy = Arc::new(armed(Vec::new(), 10));
        let source = Arc::new(FakeSource {
            slow: Duration::from_millis(80),
            ..FakeSource::new()
        });
        let coordinator = Arc::new(ReasoningCoordinator::new());
        let hint = event(&policy, 1);
        let worker_policy = policy.clone();
        let worker_source = source.clone();
        let worker_coordinator = coordinator.clone();
        let worker = thread::spawn(move || {
            let mut inbox = ObservationInbox::new();
            inbox
                .offer(&worker_policy, hint, false, &mut visible)
                .unwrap();
            inbox.capture_next(
                &worker_policy,
                &*worker_source,
                &worker_coordinator,
                &mut visible,
                &mut acknowledged,
            )
        });
        while source.captures.load(Ordering::Acquire) == 0 {
            thread::yield_now();
        }
        let epoch = policy.lock().unwrap().status().unwrap().epoch;
        policy
            .lock()
            .unwrap()
            .change(epoch, ObservationAction::Revoke)
            .unwrap();
        assert!(worker.join().unwrap().is_err());
        assert!(policy.lock().unwrap().frame_is_empty_for_test());
    }

    #[test]
    fn stale_queue_and_transient_source_retry_are_bounded() {
        let policy = armed(Vec::new(), 10);
        let source = FakeSource::new();
        source.failures.store(3, Ordering::Release);
        let coordinator = ReasoningCoordinator::new();
        let mut inbox = ObservationInbox::new();
        assert!(
            inbox
                .offer(&policy, event(&policy, 1), false, &mut visible)
                .unwrap()
        );
        for attempt in 0..=MAX_RETRIES {
            assert!(
                inbox
                    .capture_next(
                        &policy,
                        &source,
                        &coordinator,
                        &mut visible,
                        &mut acknowledged
                    )
                    .is_err()
            );
            assert_eq!(inbox.queue_len(), usize::from(attempt < MAX_RETRIES));
            if let Some(pending) = inbox.pending.as_mut() {
                pending.ready_at = Instant::now();
                inbox.last_capture_at = None;
            }
        }
        assert_eq!(source.captures.load(Ordering::Acquire), 3);
        let mut stale = event(&policy, 2);
        stale.observed_at = Instant::now() - MAX_EVENT_AGE - Duration::from_millis(1);
        assert!(!inbox.offer(&policy, stale, false, &mut visible).unwrap());
        assert_eq!(inbox.queue_len(), 0);
        assert!(
            inbox
                .offer(&policy, event(&policy, 3), false, &mut visible)
                .unwrap()
        );
        inbox.pending.as_mut().unwrap().event.observed_at =
            Instant::now() - MAX_EVENT_AGE - Duration::from_millis(1);
        assert!(matches!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .unwrap(),
            CaptureOutcome::NoWork
        ));
        assert_eq!(inbox.queue_len(), 0);
    }

    #[test]
    fn status_wait_does_not_start_capture_behind_new_interactive_owner() {
        use std::sync::mpsc;

        let policy = Arc::new(armed(Vec::new(), 10));
        let source = Arc::new(FakeSource::new());
        let coordinator = Arc::new(ReasoningCoordinator::new());
        let hint = event(&policy, 1);
        let (ack_tx, ack_rx) = mpsc::channel();
        let (continue_tx, continue_rx) = mpsc::channel();
        let worker_policy = policy.clone();
        let worker_source = source.clone();
        let worker_coordinator = coordinator.clone();
        let worker = thread::spawn(move || {
            let mut inbox = ObservationInbox::new();
            inbox
                .offer(&worker_policy, hint, false, &mut visible)
                .unwrap();
            inbox.capture_next(
                &worker_policy,
                &*worker_source,
                &worker_coordinator,
                &mut visible,
                &mut |phase| {
                    if phase == ObservationPhase::Capturing {
                        ack_tx.send(()).unwrap();
                        continue_rx.recv_timeout(Duration::from_secs(2)).unwrap();
                    }
                    Ok(())
                },
            )
        });
        ack_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let interactive = coordinator.enter(WorkKind::Interactive, None).unwrap();
        continue_tx.send(()).unwrap();
        assert!(worker.join().unwrap().is_err());
        assert_eq!(source.captures.load(Ordering::Acquire), 0);
        assert_eq!(coordinator.status().unwrap().lane, LaneState::Interactive);
        drop(interactive);
        assert_eq!(coordinator.status().unwrap().lane, LaneState::Idle);
    }

    #[test]
    fn lost_visibility_replacement_and_rejected_revision_clear_prior_pixels() {
        let policy = armed(Vec::new(), 10);
        ObservationPolicy::capture_for_turn(
            &policy,
            &FixtureSource,
            &ObservationScope::Window { id: 42 },
        )
        .unwrap();
        assert_eq!(policy.lock().unwrap().frame_bytes_for_test(), Some(16));
        let source = FakeSource::new();
        let coordinator = ReasoningCoordinator::new();
        let mut inbox = ObservationInbox::new();
        assert!(
            !inbox
                .offer(&policy, event(&policy, 1), false, &mut || {
                    Err(io::Error::new(io::ErrorKind::NotConnected, "popup hidden"))
                })
                .unwrap()
        );
        assert!(policy.lock().unwrap().frame_is_empty_for_test());

        ObservationPolicy::capture_for_turn(
            &policy,
            &FixtureSource,
            &ObservationScope::Window { id: 42 },
        )
        .unwrap();
        assert!(
            inbox
                .offer(&policy, event(&policy, 2), false, &mut visible)
                .unwrap()
        );
        source.replaced.store(true, Ordering::Release);
        assert!(
            inbox
                .capture_next(
                    &policy,
                    &source,
                    &coordinator,
                    &mut visible,
                    &mut acknowledged
                )
                .is_err()
        );
        assert!(policy.lock().unwrap().frame_is_empty_for_test());
        assert!(
            !inbox
                .offer(&policy, event(&policy, 2), false, &mut visible)
                .unwrap()
        );
        source.replaced.store(false, Ordering::Release);
        assert!(
            inbox
                .offer(&policy, event(&policy, 3), false, &mut visible)
                .unwrap()
        );
        assert!(
            inbox
                .capture_next(&policy, &source, &coordinator, &mut visible, &mut |_| {
                    Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "ACK missing",
                    ))
                })
                .is_err()
        );
        assert!(
            !inbox
                .offer(&policy, event(&policy, 3), false, &mut visible)
                .unwrap()
        );
        assert_eq!(source.captures.load(Ordering::Acquire), 0);
    }
}
