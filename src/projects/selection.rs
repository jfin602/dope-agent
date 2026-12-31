//! Daemon-owned brain identity and admission fence. A request holds a lease
//! for its full lifetime, so a project switch cannot reuse an old engine or
//! approval while that request is still capable of sending a result.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use crate::context::engine::ContextEngine;
use crate::protocol::{BrainId, ChatRef, ChatSummary, ChatUsage};
use crate::tools::terminal_sandbox::{self, SandboxRoot};

use super::{Project, Registry, canonical_source};

/// The root descriptor pins the confirmed directory identity. Workspace reads
/// use this descriptor rather than resolving model paths from the process cwd.
pub(crate) struct RootGrant {
    pub(crate) root: PathBuf,
    directory: File,
}

impl RootGrant {
    fn open(project: &Project) -> io::Result<Self> {
        let canonical = canonical_source(&project.root)?;
        if canonical != project.root {
            return Err(io::Error::other("Project root changed since registration"));
        }
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&canonical)?;
        let path_meta = std::fs::metadata(&canonical)?;
        let pinned = directory.metadata()?;
        if (path_meta.dev(), path_meta.ino()) != (pinned.dev(), pinned.ino()) {
            return Err(io::Error::other("Project root changed during selection"));
        }
        Ok(Self {
            root: canonical,
            directory,
        })
    }

    pub(crate) fn identity(&self) -> io::Result<(u64, u64)> {
        let metadata = self.directory.metadata()?;
        Ok((metadata.dev(), metadata.ino()))
    }

    pub(crate) fn directory_fd(&self) -> std::os::fd::RawFd {
        use std::os::fd::AsRawFd;
        self.directory.as_raw_fd()
    }

    pub(crate) fn check_current(&self) -> io::Result<()> {
        if canonical_source(&self.root)? != self.root {
            return Err(io::Error::other("Project root changed since selection"));
        }
        let metadata = std::fs::metadata(&self.root)?;
        if (metadata.dev(), metadata.ino()) != self.identity()? {
            return Err(io::Error::other("Project root changed since selection"));
        }
        Ok(())
    }
}

struct SelectionState {
    active: BrainId,
    name: String,
    epoch: u64,
    in_flight: usize,
    switching_chat: bool,
    private_chat: Option<PrivateChat>,
    general: Arc<Mutex<ContextEngine>>,
    project_engines: HashMap<String, Arc<Mutex<ContextEngine>>>,
    root_grant: Option<Arc<RootGrant>>,
    terminal_grant: Option<Arc<TerminalGrant>>,
    terminal_state: String,
    refresh_generation: u64,
    refresh_status: ProjectRefreshStatus,
}

/// One disposable conversation for the currently selected brain and chat.
/// It never opens a profile path, and one turn at a time owns its history.
struct PrivateChat {
    brain: BrainId,
    chat_id: String,
    engine: Arc<Mutex<ContextEngine>>,
    busy: bool,
}

/// The daemon publishes only bounded progress for the selected project's
/// documentation refresh. Old workers cannot update a newer brain epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectRefreshStatus {
    pub(crate) phase: String,
    pub(crate) processed: usize,
    pub(crate) pending: usize,
    pub(crate) error: Option<String>,
    pub(crate) generation: u64,
}

impl ProjectRefreshStatus {
    fn new(phase: &str, generation: u64) -> Self {
        Self {
            phase: phase.into(),
            processed: 0,
            pending: 0,
            error: None,
            generation,
        }
    }
}

/// A terminal grant exists only in daemon RAM. Revocation is atomic so an
/// in-flight diagnostic can stop without waiting for a brain lease to settle.
pub(crate) struct TerminalGrant {
    pub(crate) root: SandboxRoot,
    pub(crate) brain: BrainId,
    pub(crate) epoch: u64,
    pub(crate) revoked: AtomicBool,
}

impl TerminalGrant {
    fn check_locked(&self, state: &SelectionState) -> io::Result<()> {
        if self.revoked.load(Ordering::Acquire)
            || self.brain != state.active
            || self.epoch != state.epoch
            || !state
                .terminal_grant
                .as_ref()
                .is_some_and(|grant| std::ptr::eq(self, grant.as_ref()))
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Terminal grant is no longer current",
            ));
        }
        state
            .root_grant
            .as_ref()
            .ok_or_else(|| io::Error::other("Project read grant missing"))?
            .check_current()
    }

    pub(crate) fn check(&self, router: &BrainRouter) -> io::Result<()> {
        self.with_current(router, || Ok(()))
    }

    /// Linearize a short database commit or reply with revocation. Revoke
    /// cannot complete between the final scope check and this side effect.
    pub(crate) fn with_current<T>(
        &self,
        router: &BrainRouter,
        action: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        let state = router
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        self.check_locked(&state).map_err(|error| {
            io::Error::new(
                io::ErrorKind::Interrupted,
                format!("Terminal scope changed: {error}"),
            )
        })?;
        action()
    }
}

/// A lease is acquired at request admission and released only when all reply
/// writing, approval handling and turn cleanup has returned.
pub(crate) struct BrainLease {
    router: Arc<BrainRouter>,
    pub(crate) id: BrainId,
    pub(crate) name: String,
    pub(crate) epoch: u64,
    pub(crate) chat: ChatRef,
    pub(crate) private_engine: Option<Arc<Mutex<ContextEngine>>>,
    pub(crate) engine: Arc<Mutex<ContextEngine>>,
    pub(crate) root_grant: Option<Arc<RootGrant>>,
    pub(crate) terminal_grant: Option<Arc<TerminalGrant>>,
}

impl Drop for BrainLease {
    fn drop(&mut self) {
        if let Ok(mut state) = self.router.state.lock() {
            state.in_flight = state.in_flight.saturating_sub(1);
            if self.private_engine.is_some()
                && let Some(private) = state.private_chat.as_mut()
            {
                private.busy = false;
            }
        }
    }
}

/// Closes admission while the active chat row changes without holding the
/// router mutex across SQLite I/O. A failed transaction reopens admission.
struct ChatSwitchGuard<'a> {
    router: &'a BrainRouter,
}

impl Drop for ChatSwitchGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.router.state.lock() {
            state.switching_chat = false;
        }
    }
}

pub(crate) struct BrainRouter {
    state: Mutex<SelectionState>,
    select_waiting: AtomicBool,
    transcript_turn_limit: AtomicI64,
}

/// Limits settlement waits to one IPC worker per daemon. Status and Ping
/// remain available even if several clients request a switch at once.
pub(crate) struct ChatSelectWaitGuard {
    router: Arc<BrainRouter>,
}

impl Drop for ChatSelectWaitGuard {
    fn drop(&mut self) {
        self.router.select_waiting.store(false, Ordering::Release);
    }
}

impl BrainRouter {
    pub(crate) fn new(general: Arc<Mutex<ContextEngine>>) -> io::Result<Arc<Self>> {
        // Start each daemon at an unpredictable epoch so a stale client from
        // an earlier process cannot accidentally match a later selection.
        let mut bytes = [0_u8; 8];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        let initial_epoch = (u64::from_le_bytes(bytes) & i64::MAX as u64).max(1);
        Ok(Arc::new(Self {
            state: Mutex::new(SelectionState {
                active: BrainId::General,
                name: "Dope Agent".into(),
                epoch: initial_epoch,
                in_flight: 0,
                switching_chat: false,
                private_chat: None,
                general,
                project_engines: HashMap::new(),
                root_grant: None,
                terminal_grant: None,
                terminal_state: "inactive".into(),
                refresh_generation: 0,
                refresh_status: ProjectRefreshStatus::new("inactive", 0),
            }),
            select_waiting: AtomicBool::new(false),
            transcript_turn_limit: AtomicI64::new(500),
        }))
    }

    /// Set the validated daemon policy before serving requests. Each opened
    /// brain receives the same per-brain limit without sharing its contents.
    pub(crate) fn configure_transcript_turn_limit(&self, limit: i64) -> io::Result<()> {
        let general = {
            let state = self
                .state
                .lock()
                .map_err(|_| io::Error::other("Brain router poisoned"))?;
            if state.in_flight != 0 || !state.project_engines.is_empty() {
                return Err(io::Error::other(
                    "Transcript limit must be set before serving",
                ));
            }
            Arc::clone(&state.general)
        };
        general
            .lock()
            .map_err(|_| io::Error::other("General brain poisoned"))?
            .configure_transcript_turn_limit(limit)?;
        self.transcript_turn_limit.store(limit, Ordering::Release);
        Ok(())
    }

    pub(crate) fn begin_chat_select(self: &Arc<Self>) -> io::Result<ChatSelectWaitGuard> {
        self.select_waiting
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "A chat switch is already pending",
                )
            })?;
        Ok(ChatSelectWaitGuard {
            router: Arc::clone(self),
        })
    }

    /// Startup can replace the transient general engine once, before IPC
    /// admission begins. No project grant or context is restored on restart.
    pub(crate) fn set_general(&self, engine: Arc<Mutex<ContextEngine>>) -> io::Result<()> {
        engine
            .lock()
            .map_err(|_| io::Error::other("General brain poisoned"))?
            .configure_transcript_turn_limit(self.transcript_turn_limit.load(Ordering::Acquire))?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if state.in_flight != 0 || state.active != BrainId::General {
            return Err(io::Error::other("General engine already in use"));
        }
        state.general = engine;
        Ok(())
    }

    pub(crate) fn admit(self: &Arc<Self>) -> io::Result<BrainLease> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if state.switching_chat {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Chat selection is settling",
            ));
        }
        let engine = match &state.active {
            BrainId::General => Arc::clone(&state.general),
            BrainId::Project(id) => Arc::clone(
                state
                    .project_engines
                    .get(id)
                    .ok_or_else(|| io::Error::other("Selected brain unavailable"))?,
            ),
        };
        if let Some(grant) = &state.root_grant {
            grant.check_current()?;
        }
        state.in_flight = state
            .in_flight
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Too many requests"))?;
        let mut lease = BrainLease {
            router: Arc::clone(self),
            id: state.active.clone(),
            name: state.name.clone(),
            epoch: state.epoch,
            chat: ChatRef {
                id: String::new(),
                epoch: 0,
            },
            private_engine: None,
            engine,
            root_grant: state.root_grant.clone(),
            terminal_grant: state.terminal_grant.clone(),
        };
        drop(state);
        let (chat, epoch) = lease
            .engine
            .lock()
            .map_err(|_| io::Error::other("Context engine lock poisoned"))?
            .active_chat()?;
        lease.chat = ChatRef { id: chat.id, epoch };
        Ok(lease)
    }

    /// Bind a private Ask to one RAM engine for this selected scope. Existing
    /// private history is reused only after the preceding private turn ended.
    pub(crate) fn bind_private_chat(&self, lease: &mut BrainLease) -> io::Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if state.active != lease.id || state.epoch != lease.epoch || state.switching_chat {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Private chat scope changed",
            ));
        }
        let replace = state
            .private_chat
            .as_ref()
            .is_none_or(|private| private.brain != lease.id || private.chat_id != lease.chat.id);
        if replace {
            let mut engine = ContextEngine::transient()?;
            engine.configure_transcript_turn_limit(16)?;
            state.private_chat = Some(PrivateChat {
                brain: lease.id.clone(),
                chat_id: lease.chat.id.clone(),
                engine: Arc::new(Mutex::new(engine)),
                busy: false,
            });
        }
        let private = state
            .private_chat
            .as_mut()
            .expect("private chat initialized");
        if private.busy {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Another private turn is still running",
            ));
        }
        private.busy = true;
        lease.private_engine = Some(Arc::clone(&private.engine));
        Ok(())
    }

    pub(crate) fn private_chat_active(&self) -> io::Result<bool> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        Ok(state
            .private_chat
            .as_ref()
            .is_some_and(|private| private.brain == state.active && !private.chat_id.is_empty()))
    }

    pub(crate) fn close_private_chat(&self) -> io::Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if state.in_flight != 0 || state.switching_chat {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Current work is still settling",
            ));
        }
        state.private_chat = None;
        Ok(())
    }

    pub(crate) fn status(&self) -> io::Result<(BrainId, String, u64, Option<PathBuf>)> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if let Some(grant) = &state.root_grant {
            grant.check_current()?;
        }
        Ok((
            state.active.clone(),
            state.name.clone(),
            state.epoch,
            state.root_grant.as_ref().map(|grant| grant.root.clone()),
        ))
    }

    /// Only an idle, still-selected brain may change chats. The IPC caller
    /// separately rejects an uncertain provider lane before this short fence.
    pub(crate) fn select_chat(
        &self,
        brain: &BrainId,
        brain_epoch: u64,
        chat_id: &str,
        expected_chat_epoch: i64,
    ) -> io::Result<(ChatSummary, i64, u64, ChatUsage)> {
        self.change_chat(brain, brain_epoch, |engine| {
            engine.select_chat(chat_id, expected_chat_epoch)?;
            Ok(())
        })
    }

    pub(crate) fn delete_chat(
        &self,
        brain: &BrainId,
        brain_epoch: u64,
        chat_id: &str,
        expected_chat_epoch: i64,
    ) -> io::Result<(ChatSummary, i64, u64, ChatUsage)> {
        self.change_chat(brain, brain_epoch, |engine| {
            engine.delete_active_chat(chat_id, expected_chat_epoch)
        })
    }

    pub(crate) fn rename_chat(
        &self,
        brain: &BrainId,
        brain_epoch: u64,
        chat_id: &str,
        expected_chat_epoch: i64,
        title: &str,
    ) -> io::Result<(ChatSummary, i64, u64, ChatUsage)> {
        self.change_chat(brain, brain_epoch, |engine| {
            engine.rename_active_chat(chat_id, expected_chat_epoch, title)
        })
    }

    pub(crate) fn archive_chat(
        &self,
        brain: &BrainId,
        brain_epoch: u64,
        chat_id: &str,
        expected_chat_epoch: i64,
        archived: bool,
    ) -> io::Result<(ChatSummary, i64, u64, ChatUsage)> {
        self.change_chat(brain, brain_epoch, |engine| {
            engine.archive_active_chat(chat_id, expected_chat_epoch, archived)?;
            Ok(())
        })
    }

    pub(crate) fn set_chat_saved_memory(
        &self,
        brain: &BrainId,
        brain_epoch: u64,
        chat_id: &str,
        expected_chat_epoch: i64,
        enabled: bool,
    ) -> io::Result<(ChatSummary, i64, u64, ChatUsage)> {
        self.change_chat(brain, brain_epoch, |engine| {
            let (active, _) = engine.active_chat()?;
            if active.id != chat_id {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Chat selection changed; refresh and retry",
                ));
            }
            engine.set_active_saved_memory(expected_chat_epoch, enabled)?;
            Ok(())
        })
    }

    pub(crate) fn clear_chat_context(
        &self,
        brain: &BrainId,
        brain_epoch: u64,
        chat_id: &str,
        expected_chat_epoch: i64,
    ) -> io::Result<(ChatSummary, i64, u64, ChatUsage)> {
        self.change_chat(brain, brain_epoch, |engine| {
            engine.clear_active_chat_context(chat_id, expected_chat_epoch)?;
            Ok(())
        })
    }

    fn change_chat(
        &self,
        brain: &BrainId,
        brain_epoch: u64,
        change: impl FnOnce(&mut ContextEngine) -> io::Result<()>,
    ) -> io::Result<(ChatSummary, i64, u64, ChatUsage)> {
        let engine = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| io::Error::other("Brain router poisoned"))?;
            if &state.active != brain || state.epoch != brain_epoch {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Brain selection changed; refresh and retry",
                ));
            }
            if state.in_flight != 0 || state.switching_chat {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "Current work is still settling",
                ));
            }
            let engine = match brain {
                BrainId::General => Arc::clone(&state.general),
                BrainId::Project(id) => Arc::clone(
                    state
                        .project_engines
                        .get(id)
                        .ok_or_else(|| io::Error::other("Selected project brain unavailable"))?,
                ),
            };
            state.switching_chat = true;
            engine
        };
        let _switch = ChatSwitchGuard { router: self };
        let (chat, chat_epoch, usage, changed) = {
            let mut engine = engine
                .lock()
                .map_err(|_| io::Error::other("Context engine lock poisoned"))?;
            let before = engine.active_chat()?.0.id;
            change(&mut engine)?;
            let (chat, chat_epoch) = engine.active_chat()?;
            let usage = engine.transcript_usage()?;
            let changed = before != chat.id;
            (chat, chat_epoch, usage, changed)
        };
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if changed {
            state.private_chat = None;
        }
        Ok((chat.into(), chat_epoch, state.epoch, usage))
    }

    pub(crate) fn terminal_status(
        &self,
    ) -> io::Result<(BrainId, u64, Option<PathBuf>, bool, String)> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if let Some(root) = &state.root_grant {
            root.check_current()?;
        }
        Ok((
            state.active.clone(),
            state.epoch,
            state.root_grant.as_ref().map(|grant| grant.root.clone()),
            state
                .terminal_grant
                .as_ref()
                .is_some_and(|grant| !grant.revoked.load(Ordering::Acquire)),
            state.terminal_state.clone(),
        ))
    }

    /// Unlike an Ask, a documentation map does not hold a brain lease. A
    /// switch or interactive turn can supersede it; each file boundary checks
    /// this scope before any map is returned.
    pub(crate) fn document_snapshot(
        &self,
        brain: &BrainId,
        epoch: u64,
    ) -> io::Result<Arc<RootGrant>> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if !matches!(brain, BrainId::Project(_))
            || &state.active != brain
            || state.epoch != epoch
            || state.in_flight != 0
            || state.switching_chat
        {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Document map requires an idle selected project",
            ));
        }
        let root = state
            .root_grant
            .as_ref()
            .ok_or_else(|| io::Error::other("Project read grant missing"))?;
        root.check_current()?;
        Ok(Arc::clone(root))
    }

    pub(crate) fn check_document_scan(&self, brain: &BrainId, epoch: u64) -> io::Result<()> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if &state.active != brain
            || state.epoch != epoch
            || state.in_flight != 0
            || state.switching_chat
        {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Document scan yielded to a newer request or project scope",
            ));
        }
        state
            .root_grant
            .as_ref()
            .ok_or_else(|| io::Error::other("Project read grant missing"))?
            .check_current()
    }

    pub(crate) fn refresh_status(&self) -> io::Result<(BrainId, u64, ProjectRefreshStatus)> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        Ok((
            state.active.clone(),
            state.epoch,
            state.refresh_status.clone(),
        ))
    }

    /// A refresh unit copies the engine and pinned root without holding a
    /// long brain lease. Interactive turns and switches can then preempt it.
    pub(crate) fn refresh_snapshot(
        &self,
        brain: &BrainId,
        epoch: u64,
        generation: u64,
    ) -> io::Result<(Arc<RootGrant>, Arc<Mutex<ContextEngine>>)> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        let BrainId::Project(id) = brain else {
            return Err(io::Error::other("Refresh requires a project"));
        };
        if &state.active != brain
            || state.epoch != epoch
            || state.refresh_generation != generation
            || state.in_flight != 0
            || state.switching_chat
        {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Project refresh scope changed or is busy",
            ));
        }
        let root = state
            .root_grant
            .as_ref()
            .ok_or_else(|| io::Error::other("Project root missing"))?;
        root.check_current()?;
        let engine = state
            .project_engines
            .get(id)
            .ok_or_else(|| io::Error::other("Project brain missing"))?;
        Ok((Arc::clone(root), Arc::clone(engine)))
    }

    pub(crate) fn publish_refresh_status(
        &self,
        brain: &BrainId,
        epoch: u64,
        generation: u64,
        mut status: ProjectRefreshStatus,
    ) -> io::Result<bool> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if &state.active != brain || state.epoch != epoch || state.refresh_generation != generation
        {
            return Ok(false);
        }
        status.generation = generation;
        state.refresh_status = status;
        Ok(true)
    }

    /// Linearize the final short fact transaction with project switching.
    /// Provider I/O and document discovery finish before this fence.
    pub(crate) fn with_refresh_scope<T>(
        &self,
        brain: &BrainId,
        epoch: u64,
        generation: u64,
        action: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if &state.active != brain
            || state.epoch != epoch
            || state.refresh_generation != generation
            || state.in_flight != 0
            || state.switching_chat
        {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Project changed before refresh commit",
            ));
        }
        state
            .root_grant
            .as_ref()
            .ok_or_else(|| io::Error::other("Project root missing"))?
            .check_current()?;
        action()
    }

    /// An explicit retry starts a fresh bounded pass under the same selected
    /// project. Stale UI callbacks must supply the current epoch.
    #[allow(dead_code)] // Boundary 05 connects the scoped owner control.
    pub(crate) fn queue_project_refresh(&self, brain: &BrainId, epoch: u64) -> io::Result<u64> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if &state.active != brain
            || state.epoch != epoch
            || !matches!(brain, BrainId::Project(_))
            || state.in_flight != 0
            || state.switching_chat
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Project refresh scope is stale or busy",
            ));
        }
        state.refresh_generation = state.refresh_generation.wrapping_add(1);
        state.refresh_status = ProjectRefreshStatus::new("pending", state.refresh_generation);
        Ok(state.refresh_generation)
    }

    pub(crate) fn enable_terminal(&self, expected: &BrainId, epoch: u64) -> io::Result<u64> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if &state.active != expected
            || state.epoch != epoch
            || !matches!(expected, BrainId::Project(_))
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Selected project changed during terminal approval",
            ));
        }
        if state.in_flight != 0 || state.switching_chat {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Current work is still settling",
            ));
        }
        let read = state
            .root_grant
            .as_ref()
            .ok_or_else(|| io::Error::other("Project read grant missing"))?;
        read.check_current()?;
        let root = SandboxRoot::open(&read.root)?;
        if root.identity() != read.identity()? {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Project root changed during terminal approval",
            ));
        }
        terminal_sandbox::preflight(&root)?;
        state.epoch = state
            .epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Brain epoch exhausted"))?;
        if let Some(old) = state.terminal_grant.take() {
            old.revoked.store(true, Ordering::Release);
        }
        state.terminal_grant = Some(Arc::new(TerminalGrant {
            root,
            brain: state.active.clone(),
            epoch: state.epoch,
            revoked: AtomicBool::new(false),
        }));
        state.terminal_state = "checked at enable; rechecked per job".into();
        Ok(state.epoch)
    }

    pub(crate) fn revoke_terminal(&self, expected: &BrainId, epoch: u64) -> io::Result<u64> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if &state.active != expected
            || state.epoch != epoch
            || !matches!(expected, BrainId::Project(_))
            || state.terminal_grant.is_none()
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Selected project changed before terminal revoke",
            ));
        }
        state.epoch = state
            .epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Brain epoch exhausted"))?;
        if let Some(grant) = state.terminal_grant.take() {
            grant.revoked.store(true, Ordering::Release);
        }
        state.terminal_state = "revoked".into();
        Ok(state.epoch)
    }

    /// Callers hold the registry mutation lock and complete the visible
    /// confirmation before invoking this atomic brain-and-grant transition.
    pub(crate) fn select_project(&self, registry: &Registry, id: &str) -> io::Result<u64> {
        self.select_project_with_preflight(registry, id, terminal_sandbox::preflight)
    }

    fn select_project_with_preflight(
        &self,
        registry: &Registry,
        id: &str,
        preflight: impl FnOnce(&SandboxRoot) -> io::Result<()>,
    ) -> io::Result<u64> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if state.in_flight != 0 || state.switching_chat {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Current work is still settling",
            ));
        }
        drop(state);
        let project = registry.read(id)?;
        if !project.active {
            return Err(io::Error::other("Project is inactive"));
        }
        let root_grant = Arc::new(RootGrant::open(&project)?);
        crate::tools::workspace_read::verify_root(&root_grant)?;
        let database = registry.database_path(id)?;
        ContextEngine::check_current_at(&database)?;
        let mut opened = ContextEngine::open_existing_at(&database)?;
        opened
            .configure_transcript_turn_limit(self.transcript_turn_limit.load(Ordering::Acquire))?;
        let engine = Arc::new(Mutex::new(opened));
        engine
            .lock()
            .map_err(|_| io::Error::other("Project brain poisoned"))?
            .recheck_project_sources(&root_grant)?;
        // Prepare the exact terminal root before publishing either grant. A
        // missing host sandbox leaves reads usable, but a changed root does not.
        let terminal_root = SandboxRoot::open(&root_grant.root)?;
        if terminal_root.identity() != root_grant.identity()? {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Project root changed during terminal preflight",
            ));
        }
        let terminal_ready = preflight(&terminal_root);
        root_grant.check_current()?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if state.in_flight != 0 || state.switching_chat {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Current work is still settling",
            ));
        }
        root_grant.check_current()?;
        let next_epoch = state
            .epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Brain epoch exhausted"))?;
        state.epoch = next_epoch;
        if let Some(grant) = state.terminal_grant.take() {
            grant.revoked.store(true, Ordering::Release);
        }
        match terminal_ready {
            Ok(()) => {
                state.terminal_grant = Some(Arc::new(TerminalGrant {
                    root: terminal_root,
                    brain: BrainId::Project(id.into()),
                    epoch: next_epoch,
                    revoked: AtomicBool::new(false),
                }));
                state.terminal_state = "checked at selection; rechecked per job".into();
            }
            Err(error) => {
                state.terminal_state = format!("unavailable: {error}");
            }
        }
        state.project_engines.insert(id.into(), engine);
        state.refresh_generation = state.refresh_generation.wrapping_add(1);
        state.refresh_status = ProjectRefreshStatus::new("pending", state.refresh_generation);
        state.active = BrainId::Project(id.into());
        state.private_chat = None;
        state.name = project.name;
        state.root_grant = Some(root_grant);
        Ok(state.epoch)
    }

    pub(crate) fn select_general(&self) -> io::Result<u64> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if state.in_flight != 0 || state.switching_chat {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Current work is still settling",
            ));
        }
        state.epoch = state
            .epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Brain epoch exhausted"))?;
        if let Some(grant) = state.terminal_grant.take() {
            grant.revoked.store(true, Ordering::Release);
        }
        state.terminal_state = "inactive".into();
        state.refresh_status = ProjectRefreshStatus::new("inactive", state.refresh_generation);
        state.active = BrainId::General;
        state.private_chat = None;
        state.name = "Dope Agent".into();
        state.root_grant = None;
        Ok(state.epoch)
    }

    pub(crate) fn active_project_is(&self, id: &str) -> io::Result<bool> {
        let state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        Ok(state.active == BrainId::Project(id.into()))
    }

    pub(crate) fn rename_active(&self, id: &str, name: &str) -> io::Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if state.active == BrainId::Project(id.into()) {
            state.name = name.into();
        }
        Ok(())
    }

    /// A deleted inactive brain may have a cached engine from an earlier
    /// selection. Drop that handle before the registry removes its DB file.
    pub(crate) fn release_inactive(&self, id: &str) -> io::Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Brain router poisoned"))?;
        if state.active == BrainId::Project(id.into())
            || state.in_flight != 0
            || state.switching_chat
        {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Current work is still settling",
            ));
        }
        state.project_engines.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::time::{Duration, Instant};

    fn fixture() -> (
        tempfile::TempDir,
        Registry,
        Project,
        Project,
        Arc<BrainRouter>,
    ) {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".config");
        fs::DirBuilder::new().mode(0o700).create(&config).unwrap();
        let registry = Registry::new(config.join("dope-agent"));
        let root_a = temp.path().join("a");
        let root_b = temp.path().join("b");
        fs::create_dir(&root_a).unwrap();
        fs::create_dir(&root_b).unwrap();
        fs::set_permissions(&root_a, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&root_b, fs::Permissions::from_mode(0o700)).unwrap();
        let a = registry.create_existing("A", &root_a).unwrap();
        let b = registry.create_existing("B", &root_b).unwrap();
        for (project, phrase) in [(&a, "violet garden"), (&b, "amber clock")] {
            ContextEngine::open_existing_at(&registry.database_path(&project.id).unwrap())
                .unwrap()
                .commit_exchange(phrase, "recorded", false)
                .unwrap();
        }
        let general = Arc::new(Mutex::new(ContextEngine::transient().unwrap()));
        general
            .lock()
            .unwrap()
            .commit_exchange("silver river", "general", false)
            .unwrap();
        let router = BrainRouter::new(general).unwrap();
        (temp, registry, a, b, router)
    }

    #[test]
    fn private_ram_chat_ends_on_chat_and_brain_switch() {
        let (_temp, registry, project, _other, router) = fixture();
        let mut private_lease = router.admit().unwrap();
        router.bind_private_chat(&mut private_lease).unwrap();
        let private_engine = Arc::clone(private_lease.private_engine.as_ref().unwrap());
        private_engine
            .lock()
            .unwrap()
            .commit_exchange("private switch secret", "reply", false)
            .unwrap();
        drop(private_lease);

        let lease = router.admit().unwrap();
        let brain_epoch = lease.epoch;
        let (original, chat_epoch) = lease.engine.lock().unwrap().active_chat().unwrap();
        let next = lease.engine.lock().unwrap().create_chat("Next").unwrap();
        drop(lease);
        router
            .select_chat(&BrainId::General, brain_epoch, &next.id, chat_epoch)
            .unwrap();
        assert!(!router.private_chat_active().unwrap());
        let mut fresh = router.admit().unwrap();
        router.bind_private_chat(&mut fresh).unwrap();
        assert!(
            fresh
                .private_engine
                .as_ref()
                .unwrap()
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()
                .is_empty()
        );
        drop(fresh);

        let current_epoch = router.admit().unwrap().chat.epoch;
        router
            .select_chat(&BrainId::General, brain_epoch, &original.id, current_epoch)
            .unwrap();
        let mut private_lease = router.admit().unwrap();
        router.bind_private_chat(&mut private_lease).unwrap();
        drop(private_lease);
        router.select_project(&registry, &project.id).unwrap();
        assert!(!router.private_chat_active().unwrap());
    }

    #[test]
    fn switches_between_three_isolated_engines_and_resets_to_general_on_restart() {
        let (_temp, registry, a, b, router) = fixture();
        assert_eq!(
            router
                .admit()
                .unwrap()
                .engine
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()[0]
                .request,
            "silver river"
        );
        let first_epoch = router.status().unwrap().2;
        router.select_project(&registry, &a.id).unwrap();
        {
            let lease = router.admit().unwrap();
            assert_eq!(lease.id, BrainId::Project(a.id.clone()));
            assert!(lease.epoch > first_epoch);
            assert_eq!(
                lease.engine.lock().unwrap().recent_exchanges().unwrap()[0].request,
                "violet garden"
            );
            assert_eq!(lease.root_grant.as_ref().unwrap().identity().unwrap(), {
                let metadata = fs::metadata(&a.root).unwrap();
                (metadata.dev(), metadata.ino())
            });
            assert_eq!(
                router.select_general().unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
            assert_eq!(
                router.select_project(&registry, &b.id).unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
        }
        router.select_project(&registry, &b.id).unwrap();
        assert_eq!(
            router
                .admit()
                .unwrap()
                .engine
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()[0]
                .request,
            "amber clock"
        );
        router.select_general().unwrap();
        assert_eq!(
            router
                .admit()
                .unwrap()
                .engine
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()[0]
                .request,
            "silver river"
        );
        router.select_project(&registry, &a.id).unwrap();
        assert_eq!(
            router
                .admit()
                .unwrap()
                .engine
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()[0]
                .request,
            "violet garden"
        );

        let restarted =
            BrainRouter::new(Arc::new(Mutex::new(ContextEngine::transient().unwrap()))).unwrap();
        assert_eq!(restarted.status().unwrap().0, BrainId::General);
        assert!(restarted.status().unwrap().3.is_none());
        assert!(
            restarted
                .admit()
                .unwrap()
                .engine
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn corrupt_brain_and_changed_root_fail_without_changing_active_scope() {
        let (_temp, registry, a, b, router) = fixture();
        fs::write(registry.database_path(&a.id).unwrap(), b"not SQLite").unwrap();
        assert!(router.select_project(&registry, &a.id).is_err());
        assert_eq!(router.status().unwrap().0, BrainId::General);

        let moved = b.root.with_file_name("moved-b");
        fs::rename(&b.root, &moved).unwrap();
        assert!(router.select_project(&registry, &b.id).is_err());
        assert_eq!(router.status().unwrap().0, BrainId::General);
    }

    #[test]
    fn missing_sandbox_keeps_project_reads_but_never_grants_diagnostics() {
        let (_temp, registry, project, _other, router) = fixture();
        let epoch = router
            .select_project_with_preflight(&registry, &project.id, |_| {
                Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "fixture sandbox missing",
                ))
            })
            .unwrap();
        let lease = router.admit().unwrap();
        assert_eq!(lease.id, BrainId::Project(project.id));
        assert_eq!(lease.epoch, epoch);
        assert!(lease.root_grant.is_some());
        assert!(lease.terminal_grant.is_none());
        drop(lease);
        let (_, status_epoch, _, enabled, reason) = router.terminal_status().unwrap();
        assert_eq!(status_epoch, epoch);
        assert!(!enabled);
        assert!(reason.contains("fixture sandbox missing"));
    }

    #[test]
    fn selecting_v9_project_upgrades_only_its_brain() {
        let (_temp, registry, a, b, router) = fixture();
        let a_path = registry.database_path(&a.id).unwrap();
        let b_path = registry.database_path(&b.id).unwrap();
        let a_before = fs::read(&a_path).unwrap();
        let connection = rusqlite::Connection::open(&b_path).unwrap();
        connection.execute_batch("DROP TABLE chat_lifecycle; DROP TABLE chat_exchanges; DROP TABLE chat_state; DROP TABLE chats; PRAGMA user_version = 9").unwrap();
        drop(connection);

        router.select_project(&registry, &b.id).unwrap();
        assert_eq!(router.status().unwrap().0, BrainId::Project(b.id.clone()));
        assert_eq!(
            router
                .admit()
                .unwrap()
                .engine
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()[0]
                .request,
            "amber clock"
        );
        let version: i64 = rusqlite::Connection::open(&b_path)
            .unwrap()
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 14);
        assert_eq!(fs::read(&a_path).unwrap(), a_before);
    }

    #[test]
    fn revoke_at_sandbox_launch_gate_starts_no_diagnostic_child() {
        use crate::tools::terminal_sandbox::{self, Diagnostic, SandboxRequest};

        let (_temp, registry, project, _other, router) = fixture();
        let epoch = router.select_project(&registry, &project.id).unwrap();
        let brain = BrainId::Project(project.id.clone());
        let lease = router.admit().unwrap();
        let grant = lease.terminal_grant.as_ref().unwrap();
        let cancelled = AtomicBool::new(false);
        let spawned = AtomicBool::new(false);
        // The preflight may run, but revocation wins immediately before the
        // only path that can spawn the diagnostic's bwrap child.
        let launch = |command: &mut std::process::Command| {
            router.revoke_terminal(&brain, epoch)?;
            grant.with_current(&router, || {
                spawned.store(true, Ordering::Release);
                command.spawn()
            })
        };
        let result = terminal_sandbox::run(SandboxRequest {
            operation_id: 712,
            root: &grant.root,
            toolchain: None,
            diagnostic: Diagnostic::GitStatus,
            deadline: Instant::now() + Duration::from_secs(15),
            output_cap: 1024,
            cancelled: &cancelled,
            launch_gate: Some(&launch),
        });
        assert!(result.is_err());
        assert!(!spawned.load(Ordering::Acquire));
        assert!(grant.revoked.load(Ordering::Acquire));
    }
}
