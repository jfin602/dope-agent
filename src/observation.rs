//! Daemon-owned, restart-off observation consent. No model or client state grants capture.
//!
//! Every effective change advances an unpredictable per-process epoch. A turn keeps a
//! lease and checks it again around slow capture and provider work. The lock is held
//! only for these small transitions, never across I/O.

use std::fs::File;
use std::io::{self, Read};
use std::time::{Duration, Instant};

use crate::protocol::{ObservationAction, ObservationPhase, ObservationScope, ObservationStatus};

const MAX_GRANT_SECONDS: u32 = 900;
const MAX_EXCLUSIONS: usize = 16;
const MAX_APP_BYTES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // P3 connects turn leases to on-demand capture.
pub(crate) struct ObservationLease {
    pub(crate) epoch: u64,
    pub(crate) scope: ObservationScope,
}

/// Live permission lives only in the daemon. No startup setting restores a grant.
pub(crate) struct ObservationPolicy {
    epoch: u64,
    phase: ObservationPhase,
    scope: Option<ObservationScope>,
    excluded_apps: Vec<String>,
    expires_at: Option<Instant>,
}

impl ObservationPolicy {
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
        }
        Ok(())
    }

    pub(crate) fn status(&mut self) -> io::Result<ObservationStatus> {
        self.expire_if_needed()?;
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
            capture_supported: false,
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
                self.excluded_apps.clear();
                self.expires_at = None;
            }
        }
        self.status()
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
        assert_eq!(armed.phase, ObservationPhase::Armed);
        assert!(!armed.interpretation_storage_enabled);
        assert!(!armed.capture_supported);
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
        let lease = policy.lease(&window()).unwrap();
        policy.expires_at = Some(Instant::now() - Duration::from_secs(1));
        assert!(policy.validate(&lease).is_err());
        assert_eq!(policy.status().unwrap().phase, ObservationPhase::Expired);
    }
}
