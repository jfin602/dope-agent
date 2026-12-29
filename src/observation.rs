//! Daemon-owned screen permission. A saved Settings checkbox can arm the full
//! display at startup; no model output or request can grant capture.
//!
//! Every effective change advances an unpredictable per-process epoch. A turn keeps a
//! lease and checks it again around slow capture and provider work. The lock is held
//! only for these small transitions, never across I/O.

use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::protocol::{
    ObservationAction, ObservationPhase, ObservationScope, ObservationStatus, StoragePhase,
};
use crate::screen_capture::{Frame, MAX_FRAME_BYTES, ScreenSource, WindowIdentity};

const MAX_FRAME_AGE: Duration = Duration::from_secs(5);

const MAX_GRANT_SECONDS: u32 = 900;
const MAX_EXCLUSIONS: usize = 16;
const MAX_APP_BYTES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // P3 connects turn leases to on-demand capture.
pub(crate) struct ObservationLease {
    pub(crate) epoch: u64,
    pub(crate) grant_id: String,
    pub(crate) scope: ObservationScope,
    pub(crate) identity: WindowIdentity,
    pub(crate) excluded_apps: Vec<String>,
}

/// A derived write must present the live grant identity it received before
/// model I/O. The random identity is never restored after daemon restart.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // P4/P6 will use this write lease after derived records exist.
pub(crate) struct StorageLease {
    pub(crate) epoch: u64,
    pub(crate) grant_id: String,
    pub(crate) scope: ObservationScope,
}

/// Effective permission and capture leases live only in this daemon instance.
pub(crate) struct ObservationPolicy {
    epoch: u64,
    epoch_signal: Arc<AtomicU64>,
    phase: ObservationPhase,
    scope: Option<ObservationScope>,
    excluded_apps: Vec<String>,
    expires_at: Option<Instant>,
    identity: Option<WindowIdentity>,
    capture_grant_id: Option<String>,
    frame: Option<Frame>,
    background_capture: bool,
    last_background_digest: Option<(u64, u64)>,
    storage_phase: StoragePhase,
    storage_scope: Option<ObservationScope>,
    storage_expires_at: Option<Instant>,
    storage_grant_id: Option<String>,
}

impl ObservationPolicy {
    /// A saved Settings checkbox authorizes the whole X11 display until the
    /// daemon stops or the owner turns it off. The root identity is checked on
    /// every capture; no numeric window selection is exposed to the owner.
    pub(crate) fn enable_screen_monitor(
        &mut self,
        identity: WindowIdentity,
        memory_enabled: bool,
    ) -> io::Result<()> {
        if identity.id != identity.root || identity.width == 0 || identity.height == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid display identity",
            ));
        }
        let scope = ObservationScope::Display {
            name: "all".to_owned(),
        };
        let capture_grant_id = Self::fresh_grant_id()?;
        let storage_grant_id = memory_enabled.then(Self::fresh_grant_id).transpose()?;
        self.advance()?;
        self.phase = ObservationPhase::Armed;
        self.scope = Some(scope.clone());
        self.identity = Some(identity);
        self.capture_grant_id = Some(capture_grant_id);
        self.excluded_apps.clear();
        self.expires_at = None;
        self.frame = None;
        self.last_background_digest = None;
        self.reset_storage(StoragePhase::Off);
        if let Some(storage_grant_id) = storage_grant_id {
            self.storage_phase = StoragePhase::Armed;
            self.storage_scope = Some(scope);
            self.storage_grant_id = Some(storage_grant_id);
        }
        Ok(())
    }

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
            epoch_signal: Arc::new(AtomicU64::new(epoch)),
            phase: ObservationPhase::Off,
            scope: None,
            excluded_apps: Vec::new(),
            expires_at: None,
            identity: None,
            capture_grant_id: None,
            frame: None,
            background_capture: false,
            last_background_digest: None,
            storage_phase: StoragePhase::Off,
            storage_scope: None,
            storage_expires_at: None,
            storage_grant_id: None,
        }
    }

    fn reset_storage(&mut self, phase: StoragePhase) {
        self.storage_phase = phase;
        self.storage_scope = None;
        self.storage_expires_at = None;
        self.storage_grant_id = None;
    }

    fn fresh_grant_id() -> io::Result<String> {
        let mut bytes = [0_u8; 16];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    fn advance(&mut self) -> io::Result<()> {
        self.epoch = self
            .epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Observation epoch exhausted; restart the daemon"))?;
        // This is a queue invalidation hint; policy checks remain authoritative.
        self.epoch_signal.store(self.epoch, Ordering::Release);
        self.background_capture = false;
        self.last_background_digest = None;
        Ok(())
    }

    /// A context clear or delete invalidates captured frames, queued hints
    /// and in-flight leases without changing the owner's active grants.
    pub(crate) fn invalidate_work(&mut self) -> io::Result<()> {
        let interrupted = matches!(
            self.phase,
            ObservationPhase::Capturing | ObservationPhase::SendingImage
        );
        self.advance()?;
        self.frame = None;
        if interrupted && self.scope.is_some() {
            // The old capture/send fails its epoch check. Restore admission
            // for a new question instead of leaving the policy stuck busy.
            self.phase = ObservationPhase::Armed;
        }
        Ok(())
    }

    /// Let the one-hint inbox discard a revoked epoch without waiting for its
    /// cadence or the reasoning lane. The signal never authorizes capture.
    pub(crate) fn epoch_signal(&self) -> Arc<AtomicU64> {
        self.epoch_signal.clone()
    }

    fn expire_if_needed(&mut self) -> io::Result<()> {
        if self
            .storage_expires_at
            .is_some_and(|end| Instant::now() >= end)
            && matches!(
                self.storage_phase,
                StoragePhase::Armed | StoragePhase::Paused
            )
        {
            self.advance()?;
            self.reset_storage(StoragePhase::Expired);
            self.frame = None;
        }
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
            self.capture_grant_id = None;
            self.reset_storage(StoragePhase::Off);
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
            interpretation_storage_enabled: self.storage_phase == StoragePhase::Armed
                && self.phase == ObservationPhase::Armed,
            storage_phase: self.storage_phase,
            storage_scope: self.storage_scope.clone(),
            storage_expires_in_seconds: self.storage_expires_at.map(|end| {
                end.saturating_duration_since(Instant::now())
                    .as_secs()
                    .min(u64::from(u32::MAX)) as u32
            }),
            storage_grant_id: self.storage_grant_id.clone(),
            capture_supported: self.identity.is_some(),
            capture_grant_id: self.capture_grant_id.clone(),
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
                let grant_id = Self::fresh_grant_id()?;
                self.advance()?;
                self.scope = Some(scope);
                self.identity = None;
                self.capture_grant_id = Some(grant_id);
                self.frame = None;
                self.reset_storage(StoragePhase::Off);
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
                self.reset_storage(StoragePhase::Off);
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
                self.reset_storage(StoragePhase::Off);
            }
            ObservationAction::Revoke => {
                self.advance()?;
                self.phase = ObservationPhase::Off;
                self.scope = None;
                self.identity = None;
                self.capture_grant_id = None;
                self.frame = None;
                self.excluded_apps.clear();
                self.expires_at = None;
                self.reset_storage(StoragePhase::Off);
            }
            ObservationAction::StoreGrant { scope, seconds } => {
                if self.phase != ObservationPhase::Armed
                    || self.scope.as_ref() != Some(&scope)
                    || self.identity.is_none()
                    || !(1..=MAX_GRANT_SECONDS).contains(&seconds)
                {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "Active exact-window capture grant required for storage consent",
                    ));
                }
                // The requested duration is capped by the already-running
                // capture grant. Consent can never extend capture authority.
                let until = (Instant::now() + Duration::from_secs(u64::from(seconds))).min(
                    self.expires_at
                        .ok_or_else(|| io::Error::other("Capture expiry missing"))?,
                );
                let grant_id = Self::fresh_grant_id()?;
                self.advance()?;
                self.frame = None;
                self.storage_phase = StoragePhase::Armed;
                self.storage_scope = Some(scope);
                self.storage_expires_at = Some(until);
                self.storage_grant_id = Some(grant_id);
            }
            ObservationAction::StorePause => {
                if self.storage_phase != StoragePhase::Armed {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Storage consent is not active",
                    ));
                }
                self.advance()?;
                self.storage_phase = StoragePhase::Paused;
                self.frame = None;
                if matches!(
                    self.phase,
                    ObservationPhase::Capturing | ObservationPhase::SendingImage
                ) {
                    self.phase = ObservationPhase::Armed;
                }
            }
            ObservationAction::StoreResume => {
                if self.storage_phase != StoragePhase::Paused
                    || self.phase != ObservationPhase::Armed
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Storage consent cannot resume",
                    ));
                }
                self.advance()?;
                self.storage_phase = StoragePhase::Armed;
            }
            ObservationAction::StoreRevoke => {
                self.advance()?;
                self.reset_storage(StoragePhase::Off);
                self.frame = None;
                if matches!(
                    self.phase,
                    ObservationPhase::Capturing | ObservationPhase::SendingImage
                ) {
                    self.phase = ObservationPhase::Armed;
                }
            }
        }
        self.status()
    }

    /// All three independent switches must still agree immediately before a
    /// derived write. A stale grant identity or epoch cannot authorize it.
    #[allow(dead_code)] // P4/P6 use this at the derived write boundary.
    pub(crate) fn storage_lease(
        &mut self,
        persistence_enabled: bool,
        private: bool,
    ) -> io::Result<StorageLease> {
        self.expire_if_needed()?;
        if private
            || !persistence_enabled
            || self.phase != ObservationPhase::Armed
            || self.storage_phase != StoragePhase::Armed
            || self.scope != self.storage_scope
            || self.identity.is_none()
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Derived storage is not permitted",
            ));
        }
        Ok(StorageLease {
            epoch: self.epoch,
            grant_id: self
                .storage_grant_id
                .clone()
                .ok_or_else(|| io::Error::other("Storage grant identity missing"))?,
            scope: self
                .scope
                .clone()
                .ok_or_else(|| io::Error::other("Capture scope missing"))?,
        })
    }

    #[allow(dead_code)] // P4/P6 recheck after model I/O.
    pub(crate) fn validate_storage_lease(
        &mut self,
        lease: &StorageLease,
        persistence_enabled: bool,
        private: bool,
    ) -> io::Result<()> {
        let current = self.storage_lease(persistence_enabled, private)?;
        if &current != lease {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Storage consent changed",
            ));
        }
        Ok(())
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

    /// Discard a prepared background frame when its observation lease changes.
    pub(crate) fn discard_frame(&mut self, lease: &ObservationLease) {
        if self.epoch == lease.epoch {
            self.frame = None;
        }
    }

    /// Invalidate any pending pixels, including on monitor shutdown.
    pub(crate) fn clear_frame(&mut self) {
        self.frame = None;
        self.last_background_digest = None;
    }

    /// A model/proof failure did not record the last background sample.
    /// Let the timer retry unchanged pixels without disturbing a foreground frame.
    pub(crate) fn retry_background_sample(&mut self) {
        self.last_background_digest = None;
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
        let was_background = self.background_capture;
        self.background_capture = false;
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
        let duplicate = if was_background {
            // The interpretation worker moves the frame out of RAM. Retain
            // only a digest so an unchanged next sample is still skipped.
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            frame.bytes.hash(&mut hasher);
            let signature = (lease.epoch, hasher.finish());
            let same = self.last_background_digest == Some(signature);
            self.last_background_digest = Some(signature);
            same
        } else {
            self.frame
                .as_ref()
                .is_some_and(|prior| prior.epoch == lease.epoch && prior.bytes == frame.bytes)
        };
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
    pub(crate) fn capture_requested(
        policy: &std::sync::Mutex<Self>,
        source: &dyn ScreenSource,
        requested: &ObservationScope,
        private: bool,
    ) -> io::Result<bool> {
        let lease = {
            let mut state = policy
                .lock()
                .map_err(|_| io::Error::other("Observation state unavailable"))?;
            let lease = state.begin_capture(requested, private)?;
            state.background_capture = true;
            lease
        };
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
        let lease = {
            let mut state = policy
                .lock()
                .map_err(|_| io::Error::other("Observation state unavailable"))?;
            // A new question takes priority over an in-progress periodic
            // sample. Its late pixels fail the epoch check and are discarded.
            if state.background_capture && state.phase == ObservationPhase::Capturing {
                state.advance()?;
                state.phase = ObservationPhase::Armed;
            }
            state.begin_capture(requested, false)?
        };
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
            grant_id: self
                .capture_grant_id
                .clone()
                .ok_or_else(|| io::Error::other("Capture grant identity missing"))?,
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
            || self.capture_grant_id.as_ref() != Some(&lease.grant_id)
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
    use crate::screen_capture::FixtureSource;

    #[test]
    fn screen_checkbox_arms_full_display_without_expiry_or_separate_storage_prompt() {
        let mut policy = ObservationPolicy::with_epoch(42);
        let mut identity = FixtureSource::identity(1);
        identity.root = identity.id;
        policy.enable_screen_monitor(identity, true).unwrap();
        let status = policy.status().unwrap();
        assert_eq!(status.phase, ObservationPhase::Armed);
        assert_eq!(
            status.scope,
            Some(ObservationScope::Display { name: "all".into() })
        );
        assert_eq!(status.expires_in_seconds, None);
        assert_eq!(status.storage_phase, StoragePhase::Armed);
        assert!(status.capture_supported);
        policy
            .change(status.epoch, ObservationAction::Revoke)
            .unwrap();
        assert_eq!(policy.status().unwrap().phase, ObservationPhase::Off);
    }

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
    fn derived_write_requires_three_live_grants_and_rejects_stale_work() {
        let policy = armed();
        let mut state = policy.lock().unwrap();
        let mut writes = 0;
        assert!(state.storage_lease(true, false).is_err());
        assert_eq!(writes, 0);
        let epoch = state.status().unwrap().epoch;
        let status = state
            .change(
                epoch,
                ObservationAction::StoreGrant {
                    scope: scope(42),
                    seconds: 30,
                },
            )
            .unwrap();
        assert!(status.interpretation_storage_enabled);
        let lease = state.storage_lease(true, false).unwrap();
        assert!(state.validate_storage_lease(&lease, false, false).is_err());
        assert!(state.validate_storage_lease(&lease, true, true).is_err());
        assert_eq!(writes, 0);
        assert!(state.validate_storage_lease(&lease, true, false).is_ok());
        writes += 1;
        assert_eq!(writes, 1);

        let epoch = state.status().unwrap().epoch;
        state.change(epoch, ObservationAction::StorePause).unwrap();
        assert!(state.validate_storage_lease(&lease, true, false).is_err());
        let epoch = state.status().unwrap().epoch;
        state.change(epoch, ObservationAction::StoreResume).unwrap();
        assert!(state.validate_storage_lease(&lease, true, false).is_err());
        let new_lease = state.storage_lease(true, false).unwrap();
        let epoch = state.status().unwrap().epoch;
        state.change(epoch, ObservationAction::Revoke).unwrap();
        assert!(
            state
                .validate_storage_lease(&new_lease, true, false)
                .is_err()
        );
        assert_eq!(writes, 1);
    }

    #[test]
    fn storage_grants_are_restart_off_unique_and_exact_scoped() {
        let first = armed();
        let second = armed();
        let mut first = first.lock().unwrap();
        let mut second = second.lock().unwrap();
        let wrong_scope_epoch = first.status().unwrap().epoch;
        assert!(
            first
                .change(
                    wrong_scope_epoch,
                    ObservationAction::StoreGrant {
                        scope: scope(43),
                        seconds: 20
                    }
                )
                .is_err()
        );
        let first_epoch = first.status().unwrap().epoch;
        let first_status = first
            .change(
                first_epoch,
                ObservationAction::StoreGrant {
                    scope: scope(42),
                    seconds: 20,
                },
            )
            .unwrap();
        let first_id = first_status.storage_grant_id.unwrap();
        let second_epoch = second.status().unwrap().epoch;
        let second_status = second
            .change(
                second_epoch,
                ObservationAction::StoreGrant {
                    scope: scope(42),
                    seconds: 20,
                },
            )
            .unwrap();
        assert_ne!(first_id, second_status.storage_grant_id.unwrap());
        let restarted = ObservationPolicy::new().unwrap();
        assert_eq!(restarted.storage_phase, StoragePhase::Off);
        assert!(
            first
                .change(first_epoch, ObservationAction::StoreRevoke)
                .is_err()
        );
        first.storage_expires_at = Some(Instant::now() - Duration::from_millis(1));
        assert_eq!(first.status().unwrap().storage_phase, StoragePhase::Expired);
        assert!(first.storage_lease(true, false).is_err());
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
        let lease = state.lease(&scope(42)).unwrap();
        drop(state.take_for_send(&lease).unwrap());
        drop(state);
        assert!(ObservationPolicy::capture_requested(&policy, &source, &scope(42), false).unwrap());
        assert_eq!(source.calls.load(Ordering::SeqCst), 3);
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
        assert_eq!(source.calls.load(Ordering::SeqCst), 3);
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
    fn foreground_capture_preempts_background_sample_and_rejects_late_pixels() {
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
        let background = Arc::clone(&policy);
        let worker = std::thread::spawn(move || {
            ObservationPolicy::capture_requested(
                &background,
                &SlowSource {
                    entered: entered_tx,
                    release: Mutex::new(release_rx),
                },
                &scope(42),
                false,
            )
        });
        entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        let foreground = ObservationPolicy::capture_for_turn(&policy, &FixtureSource, &scope(42))
            .expect("foreground capture must not wait for the background source");
        release_tx.send(()).unwrap();
        assert!(worker.join().unwrap().is_err());
        assert_eq!(
            policy.lock().unwrap().frame.as_ref().unwrap().epoch,
            foreground.epoch
        );
    }

    #[test]
    fn context_clear_discards_background_pixels_and_restores_capture_admission() {
        let policy = armed();
        let old = {
            let mut state = policy.lock().unwrap();
            let lease = state.begin_capture(&scope(42), false).unwrap();
            state.background_capture = true;
            state.invalidate_work().unwrap();
            assert_eq!(state.phase, ObservationPhase::Armed);
            lease
        };
        let late = FixtureSource
            .capture(&old.identity, &old.excluded_apps)
            .unwrap();
        assert!(
            policy
                .lock()
                .unwrap()
                .finish_capture(&old, Ok(late))
                .is_err()
        );
        ObservationPolicy::capture_for_turn(&policy, &FixtureSource, &scope(42)).unwrap();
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
