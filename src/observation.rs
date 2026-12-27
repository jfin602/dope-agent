//! Daemon-owned, restart-off observation consent. No model or client state grants capture.
//!
//! Every effective change advances an unpredictable per-process epoch. A turn keeps a
//! lease and checks it again around slow capture and provider work. The lock is held
//! only for these small transitions, never across I/O.

use std::fs::File;
use std::io::{self, Read};
use std::time::{Duration, Instant};

use crate::protocol::{ObservationAction, ObservationPhase, ObservationScope, ObservationStatus};
use crate::screen_capture::{Frame, MAX_FRAME_BYTES, ScreenSource, WindowIdentity};

const MAX_FRAME_AGE: Duration = Duration::from_secs(5);

const MAX_GRANT_SECONDS: u32 = 900;
const MAX_EXCLUSIONS: usize = 16;
const MAX_APP_BYTES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // P3 connects turn leases to on-demand capture.
pub(crate) struct ObservationLease {
    pub(crate) epoch: u64,
    pub(crate) scope: ObservationScope,
    pub(crate) identity: WindowIdentity,
    pub(crate) excluded_apps: Vec<String>,
}

/// Live permission lives only in the daemon. No startup setting restores a grant.
pub(crate) struct ObservationPolicy {
    epoch: u64,
    phase: ObservationPhase,
    scope: Option<ObservationScope>,
    excluded_apps: Vec<String>,
    expires_at: Option<Instant>,
    identity: Option<WindowIdentity>,
    frame: Option<Frame>,
}

impl ObservationPolicy {
    #[cfg(test)]
    pub(crate) fn frame_is_empty_for_test(&self) -> bool {
        self.frame.is_none()
    }

    #[cfg(test)]
    pub(crate) fn frame_bytes_for_test(&self) -> Option<usize> {
        self.frame.as_ref().map(|frame| frame.bytes.len())
    }

    pub(crate) fn new() -> io::Result<Self> {
        // A fresh epoch also rejects grant intents recorded before daemon restart.
        let mut bytes = [0_u8; 8];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        Ok(Self::with_epoch(u64::from_ne_bytes(bytes).max(1)))
    }

    fn with_epoch(epoch: u64) -> Self {
        Self {
            epoch,
            phase: ObservationPhase::Off,
            scope: None,
            excluded_apps: Vec::new(),
            expires_at: None,
            identity: None,
            frame: None,
        }
    }

    fn advance(&mut self) -> io::Result<()> {
        self.epoch = self
            .epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Observation epoch exhausted; restart the daemon"))?;
        Ok(())
    }

    fn expire_if_needed(&mut self) -> io::Result<()> {
        if self.expires_at.is_some_and(|end| Instant::now() >= end)
            && matches!(
                self.phase,
                ObservationPhase::Armed
                    | ObservationPhase::Capturing
                    | ObservationPhase::SendingImage
                    | ObservationPhase::Paused
            )
        {
            self.advance()?;
            self.phase = ObservationPhase::Expired;
            self.expires_at = None;
            self.frame = None;
            self.identity = None;
        }
        Ok(())
    }

    pub(crate) fn status(&mut self) -> io::Result<ObservationStatus> {
        self.expire_if_needed()?;
        self.purge_stale_frame();
        Ok(ObservationStatus {
            phase: self.phase,
            epoch: self.epoch,
            scope: self.scope.clone(),
            excluded_apps: self.excluded_apps.clone(),
            expires_in_seconds: self.expires_at.map(|end| {
                end.saturating_duration_since(Instant::now())
                    .as_secs()
                    .min(u64::from(u32::MAX)) as u32
            }),
            // Stack 3 deliberately provides no interpretation-storage grant or write path.
            interpretation_storage_enabled: false,
            capture_supported: self.identity.is_some(),
        })
    }

    pub(crate) fn change(
        &mut self,
        expected_epoch: u64,
        action: ObservationAction,
    ) -> io::Result<ObservationStatus> {
        self.expire_if_needed()?;
        if expected_epoch != self.epoch {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Stale observation intent",
            ));
        }
        match action {
            ObservationAction::Grant {
                scope,
                excluded_apps,
                seconds,
            } => {
                validate_scope(&scope, &excluded_apps)?;
                if !(1..=MAX_GRANT_SECONDS).contains(&seconds) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Observation grant duration must be 1 to 900 seconds",
                    ));
                }
                self.advance()?;
                self.scope = Some(scope);
                self.identity = None;
                self.frame = None;
                self.excluded_apps = excluded_apps;
                self.expires_at = Some(Instant::now() + Duration::from_secs(u64::from(seconds)));
                self.phase = ObservationPhase::Armed;
            }
            ObservationAction::Pause => {
                if !matches!(
                    self.phase,
                    ObservationPhase::Armed
                        | ObservationPhase::Capturing
                        | ObservationPhase::SendingImage
                ) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Only an active grant can be paused",
                    ));
                }
                self.advance()?;
                self.phase = ObservationPhase::Paused;
                self.frame = None;
            }
            ObservationAction::Resume => {
                if self.phase != ObservationPhase::Paused {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Only a paused, unexpired grant can resume",
                    ));
                }
                self.advance()?;
                self.phase = ObservationPhase::Armed;
            }
            ObservationAction::Revoke => {
                self.advance()?;
                self.phase = ObservationPhase::Off;
                self.scope = None;
                self.identity = None;
                self.frame = None;
                self.excluded_apps.clear();
                self.expires_at = None;
            }
        }
        self.status()
    }

    /// Bind an identified target while the grant transition is still under the policy lock.
    /// A numeric window ID alone never admits capture.
    pub(crate) fn bind_window(&mut self, identity: WindowIdentity) -> io::Result<()> {
        if self.phase != ObservationPhase::Armed
            || self.scope != Some(ObservationScope::Window { id: identity.id })
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Window grant changed",
            ));
        }
        // A grant binds one exact target. Reusing its numeric ID for another
        // process requires a fresh owner grant and epoch, even before capture.
        if self
            .identity
            .as_ref()
            .is_some_and(|bound| bound != &identity)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Window identity changed; grant again",
            ));
        }
        self.identity = Some(identity);
        Ok(())
    }

    fn purge_stale_frame(&mut self) {
        if self
            .frame
            .as_ref()
            .is_some_and(|frame| frame.captured_at.elapsed() > MAX_FRAME_AGE)
        {
            self.frame = None;
        }
    }

    /// Discard a prepared background frame if its owner-visible status path
    /// disappears before the frame can be handed to a later worker.
    pub(crate) fn discard_frame(&mut self, lease: &ObservationLease) {
        if self.epoch == lease.epoch {
            self.frame = None;
        }
    }

    /// A lost visibility path invalidates any pending pixels, regardless of
    /// which selected-window turn placed them in the one RAM slot.
    pub(crate) fn clear_frame(&mut self) {
        self.frame = None;
    }

    /// Retain at most one recent frame. The caller must not hold the policy lock
    /// while the source performs X11 I/O.
    pub(crate) fn begin_capture(
        &mut self,
        requested: &ObservationScope,
        private: bool,
    ) -> io::Result<ObservationLease> {
        if private {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Private turns cannot observe",
            ));
        }
        let lease = self.lease(requested)?;
        self.purge_stale_frame();
        self.phase = ObservationPhase::Capturing;
        Ok(lease)
    }

    pub(crate) fn finish_capture(
        &mut self,
        lease: &ObservationLease,
        result: io::Result<Frame>,
    ) -> io::Result<bool> {
        self.validate(lease)?;
        if self.phase != ObservationPhase::Capturing {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Capture state changed",
            ));
        }
        self.phase = ObservationPhase::Armed;
        let mut frame = match result {
            Ok(frame) => frame,
            Err(error) => {
                self.frame = None;
                return Err(error);
            }
        };
        if frame.identity != lease.identity
            || frame.bytes.len() > MAX_FRAME_BYTES
            || frame.bytes.len()
                != usize::from(frame.identity.width) * usize::from(frame.identity.height) * 4
            || frame.captured_at.elapsed() > MAX_FRAME_AGE
        {
            self.frame = None;
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Capture is stale, damaged, or too large",
            ));
        }
        frame.epoch = lease.epoch;
        self.purge_stale_frame();
        let duplicate = self
            .frame
            .as_ref()
            .is_some_and(|prior| prior.epoch == lease.epoch && prior.bytes == frame.bytes);
        // A duplicate still carries a new capture time for this request.
        self.frame = Some(frame);
        Ok(duplicate)
    }

    /// Move the just-captured frame out of policy RAM for transient encoding.
    /// SendingImage begins only after all preparation and the visible stage ACK.
    pub(crate) fn take_for_send(&mut self, lease: &ObservationLease) -> io::Result<Frame> {
        self.validate(lease)?;
        self.purge_stale_frame();
        if self.phase != ObservationPhase::Armed {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Capture is not ready to send",
            ));
        }
        let frame = self
            .frame
            .take()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Fresh frame is unavailable"))?;
        if frame.epoch != lease.epoch || frame.identity != lease.identity {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Frame does not match the grant",
            ));
        }
        Ok(frame)
    }

    /// Admit a prepared image for network send at the last policy boundary.
    /// Revoke before this transition prevents send. Revocation immediately
    /// afterward invalidates the answer, but a request already admitted here
    /// may still begin transport; the policy lock is not held across HTTP I/O.
    pub(crate) fn begin_send(
        &mut self,
        lease: &ObservationLease,
        captured_at: std::time::Instant,
    ) -> io::Result<()> {
        self.validate(lease)?;
        if self.phase != ObservationPhase::Armed || captured_at.elapsed() > MAX_FRAME_AGE {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Image is stale or grant changed before send",
            ));
        }
        self.phase = ObservationPhase::SendingImage;
        Ok(())
    }

    pub(crate) fn finish_send(&mut self, lease: &ObservationLease) -> io::Result<()> {
        self.validate(lease)?;
        if self.phase != ObservationPhase::SendingImage {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Image send state changed",
            ));
        }
        self.phase = ObservationPhase::Armed;
        Ok(())
    }

    /// Source access only follows checked policy admission. A late result is
    /// dropped if revoke, expiry, pause or a new scope changed the epoch.
    #[allow(dead_code)] // P5 connects interactive requests to this capture boundary.
    pub(crate) fn capture_requested(
        policy: &std::sync::Mutex<Self>,
        source: &dyn ScreenSource,
        requested: &ObservationScope,
        private: bool,
    ) -> io::Result<bool> {
        let lease = policy
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?
            .begin_capture(requested, private)?;
        let result = source.capture(&lease.identity, &lease.excluded_apps);
        policy
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?
            .finish_capture(&lease, result)
    }

    /// The foreground turn receives the lease and may call take_for_send only
    /// after a fresh capture has been accepted under the same epoch.
    pub(crate) fn capture_for_turn(
        policy: &std::sync::Mutex<Self>,
        source: &dyn ScreenSource,
        requested: &ObservationScope,
    ) -> io::Result<ObservationLease> {
        let lease = policy
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?
            .begin_capture(requested, false)?;
        let result = source.capture(&lease.identity, &lease.excluded_apps);
        policy
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?
            .finish_capture(&lease, result)?;
        Ok(lease)
    }

    /// Return a lease only when capture is currently admitted. Private turns never call this.
    #[allow(dead_code)] // P3 connects this checked admission to capture.
    pub(crate) fn lease(&mut self, requested: &ObservationScope) -> io::Result<ObservationLease> {
        self.expire_if_needed()?;
        if self.phase != ObservationPhase::Armed || self.scope.as_ref() != Some(requested) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Observation is off or scope does not match",
            ));
        }
        Ok(ObservationLease {
            epoch: self.epoch,
            scope: requested.clone(),
            identity: self.identity.clone().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Window identity is unbound",
                )
            })?,
            excluded_apps: self.excluded_apps.clone(),
        })
    }

    #[allow(dead_code)] // P3 and P5 recheck the lease around slow I/O.
    pub(crate) fn validate(&mut self, lease: &ObservationLease) -> io::Result<()> {
        self.expire_if_needed()?;
        if !matches!(
            self.phase,
            ObservationPhase::Armed | ObservationPhase::Capturing | ObservationPhase::SendingImage
        ) || self.epoch != lease.epoch
            || self.scope.as_ref() != Some(&lease.scope)
            || self.identity.as_ref() != Some(&lease.identity)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Observation grant changed",
            ));
        }
        Ok(())
    }
}

fn validate_scope(scope: &ObservationScope, excluded_apps: &[String]) -> io::Result<()> {
    if excluded_apps.len() > MAX_EXCLUSIONS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Too many excluded apps",
        ));
    }
    if excluded_apps.iter().any(|app| {
        app.is_empty()
            || app.len() > MAX_APP_BYTES
            || !app
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    }) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid excluded app ID",
        ));
    }
    match scope {
        ObservationScope::Window { id: 0 } => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Window ID must be nonzero",
        )),
        ObservationScope::Display { name }
            if name.is_empty()
                || name.len() > 64
                || !name.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'.' | b'_' | b'-')
                }) =>
        {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid display ID",
            ))
        }
        ObservationScope::Display { .. } => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Display capture is unavailable; select one X11 window",
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> ObservationScope {
        ObservationScope::Window { id: 42 }
    }
    fn grant() -> ObservationAction {
        ObservationAction::Grant {
            scope: window(),
            excluded_apps: vec!["secret.app".into()],
            seconds: 60,
        }
    }

    fn bind(policy: &mut ObservationPolicy, id: u32) {
        policy
            .bind_window(crate::screen_capture::FixtureSource::identity(id))
            .unwrap();
    }

    #[test]
    fn restart_off_and_stale_epoch_rejects_old_work() {
        let mut first = ObservationPolicy::with_epoch(100);
        assert_eq!(first.status().unwrap().phase, ObservationPhase::Off);
        let mut fake_capture_calls = 0;
        if first.lease(&window()).is_ok() {
            fake_capture_calls += 1;
        }
        assert_eq!(fake_capture_calls, 0);
        let armed = first.change(100, grant()).unwrap();
        bind(&mut first, 42);
        assert_eq!(armed.phase, ObservationPhase::Armed);
        assert!(!armed.interpretation_storage_enabled);
        assert!(!armed.capture_supported); // The direct transition precedes identity binding.
        let lease = first.lease(&window()).unwrap();
        assert!(first.change(100, grant()).is_err());
        first.change(armed.epoch, ObservationAction::Pause).unwrap();
        assert!(first.validate(&lease).is_err());
        let paused = first.status().unwrap();
        if first.lease(&window()).is_ok() {
            fake_capture_calls += 1;
        }
        assert_eq!(fake_capture_calls, 0);
        first
            .change(paused.epoch, ObservationAction::Resume)
            .unwrap();
        assert!(first.validate(&lease).is_err());
        let resumed = first.status().unwrap();
        let changed = first
            .change(
                resumed.epoch,
                ObservationAction::Grant {
                    scope: ObservationScope::Window { id: 43 },
                    excluded_apps: vec!["other.app".into()],
                    seconds: 60,
                },
            )
            .unwrap();
        assert!(first.validate(&lease).is_err());
        if first.lease(&window()).is_ok() {
            fake_capture_calls += 1;
        }
        assert_eq!(fake_capture_calls, 0);
        assert_eq!(changed.excluded_apps, ["other.app"]);
        first
            .change(changed.epoch, ObservationAction::Revoke)
            .unwrap();
        if first.lease(&window()).is_ok() {
            fake_capture_calls += 1;
        }
        assert_eq!(fake_capture_calls, 0);
        assert!(first.validate(&lease).is_err());

        let mut restarted = ObservationPolicy::with_epoch(900);
        assert_eq!(restarted.status().unwrap().phase, ObservationPhase::Off);
        assert!(restarted.change(100, grant()).is_err());
    }

    #[test]
    fn invalid_scope_exclusions_and_expiry_fail_closed() {
        let mut policy = ObservationPolicy::with_epoch(1);
        assert!(
            policy
                .change(
                    1,
                    ObservationAction::Grant {
                        scope: ObservationScope::Window { id: 0 },
                        excluded_apps: vec![],
                        seconds: 60
                    }
                )
                .is_err()
        );
        assert!(
            policy
                .change(
                    1,
                    ObservationAction::Grant {
                        scope: ObservationScope::Display { name: ":0".into() },
                        excluded_apps: vec!["secret".into()],
                        seconds: 60
                    }
                )
                .is_err()
        );
        assert!(
            policy
                .change(
                    1,
                    ObservationAction::Grant {
                        scope: window(),
                        excluded_apps: vec!["a".repeat(65)],
                        seconds: 60
                    }
                )
                .is_err()
        );
        assert_eq!(policy.status().unwrap().phase, ObservationPhase::Off);
        policy.change(1, grant()).unwrap();
        bind(&mut policy, 42);
        let lease = policy.lease(&window()).unwrap();
        policy.expires_at = Some(Instant::now() - Duration::from_secs(1));
        assert!(policy.validate(&lease).is_err());
        assert_eq!(policy.status().unwrap().phase, ObservationPhase::Expired);
    }
}

#[cfg(test)]
mod capture_tests {
    use super::*;
    use crate::screen_capture::{FixtureSource, ScreenSource};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};

    struct CountingSource {
        calls: AtomicUsize,
    }
    impl ScreenSource for CountingSource {
        fn identify(&self, id: u32, excluded: &[String]) -> io::Result<WindowIdentity> {
            FixtureSource.identify(id, excluded)
        }
        fn capture(&self, baseline: &WindowIdentity, excluded: &[String]) -> io::Result<Frame> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            FixtureSource.capture(baseline, excluded)
        }
    }
    fn scope(id: u32) -> ObservationScope {
        ObservationScope::Window { id }
    }
    fn armed() -> Mutex<ObservationPolicy> {
        let mut policy = ObservationPolicy::with_epoch(1);
        policy
            .change(
                1,
                ObservationAction::Grant {
                    scope: scope(42),
                    excluded_apps: vec!["secret.app".into()],
                    seconds: 60,
                },
            )
            .unwrap();
        policy.bind_window(FixtureSource::identity(42)).unwrap();
        Mutex::new(policy)
    }

    #[test]
    fn bound_window_cannot_change_identity_without_a_new_grant() {
        let policy = armed();
        let mut state = policy.lock().unwrap();
        let original = FixtureSource::identity(42);
        let mut replacement = original.clone();
        replacement.pid += 1;
        assert!(state.bind_window(replacement).is_err());
        assert_eq!(state.identity.as_ref(), Some(&original));
        assert!(state.bind_window(original).is_ok());
    }

    #[test]
    fn capture_requires_exact_active_nonprivate_grant() {
        let source = CountingSource {
            calls: AtomicUsize::new(0),
        };
        let off = Mutex::new(ObservationPolicy::with_epoch(1));
        assert!(ObservationPolicy::capture_requested(&off, &source, &scope(42), false).is_err());
        let policy = armed();
        assert!(ObservationPolicy::capture_requested(&policy, &source, &scope(42), true).is_err());
        assert!(ObservationPolicy::capture_requested(&policy, &source, &scope(43), false).is_err());
        assert_eq!(source.calls.load(Ordering::SeqCst), 0);
        assert!(
            !ObservationPolicy::capture_requested(&policy, &source, &scope(42), false).unwrap()
        );
        assert!(ObservationPolicy::capture_requested(&policy, &source, &scope(42), false).unwrap());
        assert_eq!(
            policy.lock().unwrap().frame.as_ref().unwrap().bytes.len(),
            16
        );
        assert_eq!(source.calls.load(Ordering::SeqCst), 2);
        let mut state = policy.lock().unwrap();
        let epoch = state.status().unwrap().epoch;
        state.change(epoch, ObservationAction::Pause).unwrap();
        assert!(state.frame.is_none());
        drop(state);
        assert!(ObservationPolicy::capture_requested(&policy, &source, &scope(42), false).is_err());
        let mut state = policy.lock().unwrap();
        let epoch = state.status().unwrap().epoch;
        state.change(epoch, ObservationAction::Revoke).unwrap();
        assert!(state.frame.is_none());
        drop(state);
        assert!(ObservationPolicy::capture_requested(&policy, &source, &scope(42), false).is_err());
        assert_eq!(source.calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn rejected_identity_and_damaged_frames_never_enter_ram() {
        let mut policy = ObservationPolicy::with_epoch(1);
        policy
            .change(
                1,
                ObservationAction::Grant {
                    scope: scope(42),
                    excluded_apps: vec!["fixture.app".into()],
                    seconds: 60,
                },
            )
            .unwrap();
        assert!(FixtureSource.identify(42, &policy.excluded_apps).is_err());
        assert!(policy.lease(&scope(42)).is_err());
        let policy = armed();
        let lease = policy
            .lock()
            .unwrap()
            .begin_capture(&scope(42), false)
            .unwrap();
        let mut frame = FixtureSource
            .capture(&lease.identity, &lease.excluded_apps)
            .unwrap();
        frame.identity.pid += 1; // Window ID reuse with different identity.
        assert!(
            policy
                .lock()
                .unwrap()
                .finish_capture(&lease, Ok(frame))
                .is_err()
        );
        assert!(policy.lock().unwrap().frame.is_none());
        let lease = policy
            .lock()
            .unwrap()
            .begin_capture(&scope(42), false)
            .unwrap();
        let mut frame = FixtureSource
            .capture(&lease.identity, &lease.excluded_apps)
            .unwrap();
        frame.identity.width += 1; // Geometry changed while retrieving pixels.
        assert!(
            policy
                .lock()
                .unwrap()
                .finish_capture(&lease, Ok(frame))
                .is_err()
        );
        let lease = policy
            .lock()
            .unwrap()
            .begin_capture(&scope(42), false)
            .unwrap();
        let mut frame = FixtureSource
            .capture(&lease.identity, &lease.excluded_apps)
            .unwrap();
        frame.bytes = vec![0; MAX_FRAME_BYTES + 1];
        assert!(
            policy
                .lock()
                .unwrap()
                .finish_capture(&lease, Ok(frame))
                .is_err()
        );
        assert!(policy.lock().unwrap().frame.is_none());
    }

    #[test]
    fn revoke_during_capture_discards_late_result_and_age_purges_slot() {
        let policy = Arc::new(armed());
        let lease = policy
            .lock()
            .unwrap()
            .begin_capture(&scope(42), false)
            .unwrap();
        let frame = FixtureSource
            .capture(&lease.identity, &lease.excluded_apps)
            .unwrap();
        let mut state = policy.lock().unwrap();
        let epoch = state.status().unwrap().epoch;
        state.change(epoch, ObservationAction::Revoke).unwrap();
        assert!(state.finish_capture(&lease, Ok(frame)).is_err());
        assert!(state.frame.is_none());
        drop(state);
        let policy = armed();
        ObservationPolicy::capture_requested(&policy, &FixtureSource, &scope(42), false).unwrap();
        let mut state = policy.lock().unwrap();
        state.frame.as_mut().unwrap().captured_at =
            Instant::now() - MAX_FRAME_AGE - Duration::from_secs(1);
        state.status().unwrap();
        assert!(state.frame.is_none());
    }

    #[test]
    fn concurrent_revoke_does_not_hold_lock_or_accept_late_pixels() {
        struct SlowSource {
            entered: mpsc::Sender<()>,
            release: Mutex<mpsc::Receiver<()>>,
        }
        impl ScreenSource for SlowSource {
            fn identify(&self, id: u32, excluded: &[String]) -> io::Result<WindowIdentity> {
                FixtureSource.identify(id, excluded)
            }
            fn capture(&self, baseline: &WindowIdentity, excluded: &[String]) -> io::Result<Frame> {
                self.entered.send(()).unwrap();
                self.release.lock().unwrap().recv().unwrap();
                FixtureSource.capture(baseline, excluded)
            }
        }
        let policy = Arc::new(armed());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let source = SlowSource {
            entered: entered_tx,
            release: Mutex::new(release_rx),
        };
        let worker_policy = Arc::clone(&policy);
        let worker = std::thread::spawn(move || {
            ObservationPolicy::capture_requested(&worker_policy, &source, &scope(42), false)
        });
        entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        let mut state = policy
            .try_lock()
            .expect("capture must not hold the policy lock during X11 I/O");
        assert_eq!(state.phase, ObservationPhase::Capturing);
        let epoch = state.status().unwrap().epoch;
        state.change(epoch, ObservationAction::Revoke).unwrap();
        drop(state);
        release_tx.send(()).unwrap();
        assert!(worker.join().unwrap().is_err());
        assert!(policy.lock().unwrap().frame.is_none());
    }

    #[test]
    fn fixture_capture_cost_and_slot_capacity() {
        let policy = armed();
        let started = Instant::now();
        for _ in 0..1_000 {
            ObservationPolicy::capture_requested(&policy, &FixtureSource, &scope(42), false)
                .unwrap();
        }
        let state = policy.lock().unwrap();
        assert_eq!(state.frame.as_ref().unwrap().bytes.len(), 16);
        println!(
            "1,000 synthetic 2x2 captures: {:?}; one retained frame: 16 bytes",
            started.elapsed()
        );
    }
}
