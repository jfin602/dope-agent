//! Admission to the one configured reasoning model. A lease owns the lane,
//! but its mutex is held only while changing queue state, never during I/O.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

const MAX_INTERACTIVE_WAITERS: usize = 8;
const MAX_BACKGROUND_WAITERS: usize = 2;
const WAIT_SLICE: Duration = Duration::from_millis(50);
const MAX_BACKGROUND_QUEUE_WAIT: Duration = Duration::from_secs(5);
const BACKGROUND_RETRY_BASE: Duration = Duration::from_millis(250);
const BACKGROUND_RETRY_MAX: Duration = Duration::from_secs(4);

/// A caller may reschedule a rejected maintenance unit after this bounded
/// pause. The worker added in P6 owns the retry count and must recheck its
/// permission and source freshness before attempting admission again.
#[allow(dead_code)] // P6 consumes this policy when observation work is scheduled.
pub(crate) fn background_retry_delay(attempt: u32) -> Duration {
    BACKGROUND_RETRY_BASE
        .saturating_mul(1u32.checked_shl(attempt.min(4)).unwrap_or(16))
        .min(BACKGROUND_RETRY_MAX)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkKind {
    Interactive,
    Observation,
    #[allow(dead_code)] // P7 uses the third priority after P1 establishes admission.
    Consolidation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LaneState {
    Idle,
    Interactive,
    Observation,
    Consolidation,
    Settling,
}

impl LaneState {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Interactive => "interactive",
            Self::Observation => "observation",
            Self::Consolidation => "consolidation",
            Self::Settling => "settling",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CoordinatorStatus {
    pub lane: LaneState,
    pub interactive_waiting: usize,
    pub observation_waiting: usize,
    pub consolidation_waiting: usize,
    pub longest_wait: Duration,
}

struct Waiter {
    ticket: u64,
    kind: WorkKind,
    arrived: Instant,
}

struct State {
    lane: LaneState,
    waiters: VecDeque<Waiter>,
    next_ticket: u64,
    shutdown: bool,
    last_interactive: Instant,
    foreground_generation: u64,
    consolidation_pending: usize,
}

/// A settling lane is deliberately unavailable. A transport abort does not
/// establish that the model backend stopped generating its previous request.
pub(crate) struct ReasoningCoordinator {
    state: Mutex<State>,
    changed: Condvar,
}

impl ReasoningCoordinator {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(State {
                lane: LaneState::Idle,
                waiters: VecDeque::new(),
                next_ticket: 1,
                shutdown: false,
                last_interactive: Instant::now(),
                foreground_generation: 0,
                consolidation_pending: 0,
            }),
            changed: Condvar::new(),
        }
    }

    /// Interactive arrivals take priority over queued maintenance, while
    /// equal-priority arrivals retain their admission order.
    pub(crate) fn enter(
        &self,
        kind: WorkKind,
        cancelled: Option<&AtomicBool>,
    ) -> io::Result<ReasoningLease<'_>> {
        self.enter_with_wait_limit(kind, cancelled, MAX_BACKGROUND_QUEUE_WAIT)
    }

    /// A capture hint never waits with the popup showing Capturing. A ready
    /// interactive turn or an occupied lane wins atomically at this boundary.
    pub(crate) fn try_enter_background(&self, kind: WorkKind) -> io::Result<ReasoningLease<'_>> {
        debug_assert!(kind != WorkKind::Interactive);
        self.enter_with_wait_limit(kind, None, Duration::ZERO)
    }

    fn enter_with_wait_limit(
        &self,
        kind: WorkKind,
        cancelled: Option<&AtomicBool>,
        background_wait_limit: Duration,
    ) -> io::Result<ReasoningLease<'_>> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Reasoning state poisoned"))?;
        let waiting = state
            .waiters
            .iter()
            .filter(|waiter| waiter.kind == kind)
            .count();
        let capacity = if kind == WorkKind::Interactive {
            MAX_INTERACTIVE_WAITERS
        } else {
            MAX_BACKGROUND_WAITERS
        };
        if state.shutdown || state.lane == LaneState::Settling || waiting >= capacity {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Reasoning lane unavailable or queue full",
            ));
        }
        let ticket = state.next_ticket;
        state.next_ticket = state.next_ticket.wrapping_add(1);
        state.waiters.push_back(Waiter {
            ticket,
            kind,
            arrived: Instant::now(),
        });
        if kind == WorkKind::Interactive {
            // Even a cancelled or private turn invalidates a queued
            // maintenance snapshot before it can become model work.
            state.foreground_generation = state.foreground_generation.wrapping_add(1);
        }
        loop {
            if state.shutdown
                || state.lane == LaneState::Settling
                || cancelled.is_some_and(|flag| flag.load(Ordering::Acquire))
            {
                state.waiters.retain(|waiter| waiter.ticket != ticket);
                self.changed.notify_all();
                let kind = if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire)) {
                    io::ErrorKind::Interrupted
                } else {
                    io::ErrorKind::WouldBlock
                };
                return Err(io::Error::new(
                    kind,
                    "Reasoning lane unavailable or turn cancelled",
                ));
            }
            let first = state
                .waiters
                .iter()
                .filter(|waiter| waiter.kind == WorkKind::Interactive)
                .map(|waiter| waiter.ticket)
                .next()
                .or_else(|| {
                    state
                        .waiters
                        .iter()
                        .filter(|waiter| waiter.kind == WorkKind::Observation)
                        .map(|waiter| waiter.ticket)
                        .next()
                })
                .or_else(|| state.waiters.front().map(|waiter| waiter.ticket));
            if state.lane == LaneState::Idle && first == Some(ticket) {
                state.waiters.retain(|waiter| waiter.ticket != ticket);
                state.lane = match kind {
                    WorkKind::Interactive => LaneState::Interactive,
                    WorkKind::Observation => LaneState::Observation,
                    WorkKind::Consolidation => LaneState::Consolidation,
                };
                if kind == WorkKind::Interactive {
                    state.last_interactive = Instant::now();
                }
                return Ok(ReasoningLease {
                    coordinator: self,
                    provider_started: false,
                    provider_settled: true,
                    released: false,
                });
            }
            if kind != WorkKind::Interactive
                && state
                    .waiters
                    .iter()
                    .find(|waiter| waiter.ticket == ticket)
                    .is_some_and(|waiter| waiter.arrived.elapsed() >= background_wait_limit)
            {
                state.waiters.retain(|waiter| waiter.ticket != ticket);
                self.changed.notify_all();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Background reasoning queue wait expired",
                ));
            }
            let (next, _) = self
                .changed
                .wait_timeout(state, WAIT_SLICE)
                .map_err(|_| io::Error::other("Reasoning state poisoned"))?;
            state = next;
        }
    }

    pub(crate) fn status(&self) -> io::Result<CoordinatorStatus> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Reasoning state poisoned"))?;
        Ok(CoordinatorStatus {
            lane: state.lane,
            interactive_waiting: state
                .waiters
                .iter()
                .filter(|waiter| waiter.kind == WorkKind::Interactive)
                .count(),
            observation_waiting: state
                .waiters
                .iter()
                .filter(|waiter| waiter.kind == WorkKind::Observation)
                .count(),
            consolidation_waiting: if state.lane == LaneState::Consolidation {
                0
            } else {
                state.consolidation_pending
            } + state
                .waiters
                .iter()
                .filter(|waiter| waiter.kind == WorkKind::Consolidation)
                .count(),
            longest_wait: state
                .waiters
                .front()
                .map_or(Duration::ZERO, |waiter| waiter.arrived.elapsed()),
        })
    }

    /// A daemon scheduler admits background work only after a quiet period.
    /// Admission itself is checked again atomically by `try_enter_background`.
    pub(crate) fn idle_for(&self, duration: Duration) -> io::Result<bool> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Reasoning state poisoned"))?;
        Ok(!state.shutdown
            && state.lane == LaneState::Idle
            && state.waiters.is_empty()
            && state.last_interactive.elapsed() >= duration)
    }

    pub(crate) fn foreground_generation(&self) -> io::Result<u64> {
        self.state
            .lock()
            .map(|state| state.foreground_generation)
            .map_err(|_| io::Error::other("Reasoning state poisoned"))
    }

    /// The daemon owns at most one queued consolidation source. Its count is
    /// reported alongside coordinator waiters without exposing source text.
    pub(crate) fn set_consolidation_pending(&self, pending: usize) -> io::Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Reasoning state poisoned"))?;
        state.consolidation_pending = pending.min(1);
        Ok(())
    }

    /// Only a separately observed backend completion may clear uncertainty.
    #[cfg(test)]
    pub(crate) fn confirm_settled(&self) -> io::Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Reasoning state poisoned"))?;
        if state.lane == LaneState::Settling {
            state.lane = LaneState::Idle;
            self.changed.notify_all();
        }
        Ok(())
    }

    pub(crate) fn shutdown(&self) -> io::Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Reasoning state poisoned"))?;
        state.shutdown = true;
        self.changed.notify_all();
        Ok(())
    }
}

pub(crate) struct ReasoningLease<'a> {
    coordinator: &'a ReasoningCoordinator,
    provider_started: bool,
    provider_settled: bool,
    released: bool,
}

impl ReasoningLease<'_> {
    pub(crate) fn provider_started(&mut self) {
        self.provider_started = true;
        self.provider_settled = false;
    }

    pub(crate) fn provider_settled(&mut self) {
        self.provider_settled = true;
    }

    fn finish(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        if let Ok(mut state) = self.coordinator.state.lock() {
            if state.lane == LaneState::Interactive {
                state.last_interactive = Instant::now();
            }
            state.lane = if self.provider_started && !self.provider_settled {
                LaneState::Settling
            } else {
                LaneState::Idle
            };
            self.coordinator.changed.notify_all();
        }
    }
}

impl Drop for ReasoningLease<'_> {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, mpsc};
    use std::thread;

    fn wait_for(coordinator: &ReasoningCoordinator, expected: impl Fn(CoordinatorStatus) -> bool) {
        for _ in 0..100 {
            if expected(coordinator.status().unwrap()) {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("Coordinator did not reach expected fixture state");
    }

    #[test]
    fn interactive_arrival_overtakes_queued_maintenance_without_holding_mutex() {
        let coordinator = Arc::new(ReasoningCoordinator::new());
        let active = coordinator.enter(WorkKind::Interactive, None).unwrap();
        let (events, received) = mpsc::channel();
        let background = coordinator.clone();
        let background_events = events.clone();
        let observation = thread::spawn(move || {
            let _lease = background.enter(WorkKind::Observation, None).unwrap();
            background_events.send("observation").unwrap();
        });
        wait_for(&coordinator, |status| status.observation_waiting == 1);
        let foreground = coordinator.clone();
        let interactive = thread::spawn(move || {
            let _lease = foreground.enter(WorkKind::Interactive, None).unwrap();
            events.send("interactive").unwrap();
        });
        wait_for(&coordinator, |status| status.interactive_waiting == 1);
        assert!(coordinator.status().unwrap().longest_wait > Duration::ZERO);
        drop(active);
        assert_eq!(
            received.recv_timeout(Duration::from_secs(2)).unwrap(),
            "interactive"
        );
        assert_eq!(
            received.recv_timeout(Duration::from_secs(2)).unwrap(),
            "observation"
        );
        interactive.join().unwrap();
        observation.join().unwrap();
    }

    #[test]
    fn unknown_transport_settlement_blocks_competing_work_until_observed() {
        let coordinator = ReasoningCoordinator::new();
        let mut active = coordinator.enter(WorkKind::Observation, None).unwrap();
        active.provider_started();
        drop(active);
        assert_eq!(coordinator.status().unwrap().lane, LaneState::Settling);
        assert_eq!(
            coordinator
                .enter(WorkKind::Interactive, None)
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        coordinator.confirm_settled().unwrap();
        let mut interactive = coordinator.enter(WorkKind::Interactive, None).unwrap();
        interactive.provider_started();
        interactive.provider_settled();
        drop(interactive);
        assert_eq!(coordinator.status().unwrap().lane, LaneState::Idle);
    }

    #[test]
    fn running_background_unit_finishes_before_ready_interactive_work() {
        let coordinator = Arc::new(ReasoningCoordinator::new());
        let mut background = coordinator.enter(WorkKind::Observation, None).unwrap();
        background.provider_started();
        let (started_tx, started_rx) = mpsc::channel();
        let source = coordinator.clone();
        let interactive = thread::spawn(move || {
            let _lease = source.enter(WorkKind::Interactive, None).unwrap();
            started_tx.send(()).unwrap();
        });
        wait_for(&coordinator, |status| status.interactive_waiting == 1);
        assert_eq!(coordinator.status().unwrap().lane, LaneState::Observation);
        assert!(started_rx.try_recv().is_err());
        background.provider_settled();
        drop(background);
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        interactive.join().unwrap();
        assert_eq!(coordinator.status().unwrap().lane, LaneState::Idle);
    }

    #[test]
    fn bounded_queue_and_shutdown_reject_waiters() {
        let coordinator = Arc::new(ReasoningCoordinator::new());
        let active = coordinator.enter(WorkKind::Interactive, None).unwrap();
        let mut workers = Vec::new();
        for _ in 0..MAX_BACKGROUND_WAITERS {
            let source = coordinator.clone();
            workers.push(thread::spawn(move || {
                source.enter(WorkKind::Observation, None).map(|_| ())
            }));
        }
        wait_for(&coordinator, |status| {
            status.observation_waiting == MAX_BACKGROUND_WAITERS
        });
        assert_eq!(
            coordinator
                .enter(WorkKind::Observation, None)
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        coordinator.shutdown().unwrap();
        for worker in workers {
            assert_eq!(
                worker.join().unwrap().unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
        }
        drop(active);
        assert_eq!(
            coordinator
                .enter(WorkKind::Interactive, None)
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn queued_cancellation_and_background_wait_expiry_leave_no_orphans() {
        let coordinator = Arc::new(ReasoningCoordinator::new());
        let active = coordinator.enter(WorkKind::Interactive, None).unwrap();
        let cancelled = Arc::new(AtomicBool::new(false));
        let source = coordinator.clone();
        let flag = cancelled.clone();
        let queued = thread::spawn(move || {
            source
                .enter(WorkKind::Interactive, Some(&flag))
                .err()
                .unwrap()
                .kind()
        });
        wait_for(&coordinator, |status| status.interactive_waiting == 1);
        cancelled.store(true, Ordering::Release);
        assert_eq!(queued.join().unwrap(), io::ErrorKind::Interrupted);
        assert_eq!(coordinator.status().unwrap().interactive_waiting, 0);

        let timeout = coordinator
            .enter_with_wait_limit(WorkKind::Observation, None, Duration::from_millis(25))
            .err()
            .unwrap();
        assert_eq!(timeout.kind(), io::ErrorKind::TimedOut);
        assert_eq!(coordinator.status().unwrap().observation_waiting, 0);
        assert_eq!(background_retry_delay(0), Duration::from_millis(250));
        assert_eq!(background_retry_delay(20), BACKGROUND_RETRY_MAX);
        drop(active);
    }
}
