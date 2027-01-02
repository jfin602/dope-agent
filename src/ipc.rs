use crate::projects::{self, Registry};
use crate::protocol::{
    BrainId, ChatExportTicket, Decision, MemoryTarget, ObservationAction, ProjectDocEntry,
    ProjectEntry, Request, Response, StreamEvent, TurnActivity,
};
use crate::speech_ipc::SpeechShared;

mod chat_export;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config::AgentConfig;
use std::sync::{Arc, LazyLock, Mutex};

use tracing::{info, warn};

pub(crate) const MAX_FRAME_BYTES: usize = 4096;
const MAX_WORKERS: usize = 8;

/// A duplicate live request cannot enter the provider or repeat an action
/// while its first socket is still running. Durable reconciliation happens in
/// the context engine after this short RAM reservation succeeds.
static ACTIVE_TURN_KEYS: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

struct TurnKeyLease(String);

impl TurnKeyLease {
    fn reserve(key: &str) -> io::Result<Self> {
        let mut active = ACTIVE_TURN_KEYS
            .lock()
            .map_err(|_| io::Error::other("Turn key state poisoned"))?;
        if !active.insert(key.to_owned()) {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "This turn is still in progress",
            ));
        }
        Ok(Self(key.to_owned()))
    }
}

impl Drop for TurnKeyLease {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE_TURN_KEYS.lock() {
            active.remove(&self.0);
        }
    }
}

/// Management mutations wait for admitted work and uncertain provider
/// settlement before publishing a new chat epoch to any client.
fn wait_chat_change(
    config: &AgentConfig,
    brain: BrainId,
    change: impl Fn(
        &crate::projects::selection::BrainRouter,
    ) -> io::Result<(
        crate::protocol::ChatSummary,
        i64,
        u64,
        crate::protocol::ChatUsage,
    )>,
) -> io::Result<Response> {
    let _waiting = config.brains.begin_chat_select()?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if config.reasoning.status()?.lane != crate::inference::coordinator::LaneState::Settling {
            match change(&config.brains) {
                Ok((chat, chat_epoch, brain_epoch, usage)) => {
                    return Ok(Response::ChatStatus {
                        brain,
                        brain_epoch,
                        chat,
                        chat_epoch,
                        usage,
                        private_active: config.brains.private_chat_active()?,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error),
            }
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Current turn or provider transport has not safely settled; chat is unchanged",
            ));
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn verified_export(
    engine: &crate::context::engine::ContextEngine,
    ticket: &ChatExportTicket,
) -> io::Result<crate::context::engine::RenderedExport> {
    let rendered = engine.render_chat_export(
        &ticket.brain,
        &ticket.chat_id,
        ticket.expected_chat_epoch,
        &ticket.turns,
        ticket.include_tool_backed,
        &ticket.exported_at,
    )?;
    if rendered.sha256 != ticket.sha256
        || rendered.markdown.len() != ticket.bytes
        || rendered.included_turns != ticket.included_turns
        || rendered.omitted_tool_backed != ticket.omitted_tool_backed
        || rendered.omitted_ineligible != ticket.omitted_ineligible
        || rendered.completeness != ticket.completeness
    {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Transcript changed after preview; preview again",
        ));
    }
    Ok(rendered)
}

fn export_chunk(markdown: &str, offset: usize) -> io::Result<Response> {
    if offset > markdown.len() || !markdown.is_char_boundary(offset) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid export chunk offset",
        ));
    }
    // Keep even worst-case JSON escaping below the 4 KiB owner IPC frame.
    let mut end = (offset + 512).min(markdown.len());
    while !markdown.is_char_boundary(end) {
        end -= 1;
    }
    Ok(Response::ChatExportChunk {
        offset,
        text: markdown[offset..end].to_owned(),
        next_offset: (end < markdown.len()).then_some(end),
    })
}

// Shared socket location for the client and server
pub fn socket_path() -> io::Result<PathBuf> {
    let dir = env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is missing"))?;

    Ok(PathBuf::from(dir).join("dope-agent.sock"))
}

pub struct IpcServer {
    listener: UnixListener,
    _lock: File,
    path: PathBuf,
    socket_id: (u64, u64),
    workers: Vec<JoinHandle<()>>,
    config: Arc<AgentConfig>,
    speech: Arc<SpeechShared>,
    speech_stop: Arc<AtomicBool>,
    speech_lifecycle: Vec<JoinHandle<()>>,
}

impl IpcServer {
    pub fn bind(config: Arc<AgentConfig>) -> io::Result<Self> {
        Self::bind_at(socket_path()?, config)
    }

    fn bind_at(path: PathBuf, config: Arc<AgentConfig>) -> io::Result<Self> {
        // Keep the lock file in place so a second process cannot lock a new inode.
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock()?;

        // Check whether the socket already exists.
        match fs::symlink_metadata(&path) {
            Ok(metadata) => {
                if !metadata.file_type().is_socket() {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "Socket path contains another file",
                    ));
                }

                match UnixStream::connect(&path) {
                    Ok(_) => {
                        return Err(io::Error::new(
                            io::ErrorKind::AddrInUse,
                            "Agent socket is already active",
                        ));
                    }

                    Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                        // Socket exists, but nobody is listening.
                        fs::remove_file(&path)?;
                    }

                    Err(error) => return Err(error),
                }
            }

            Err(error) if error.kind() == io::ErrorKind::NotFound => {}

            Err(error) => return Err(error),
        }

        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        let metadata = fs::metadata(&path)?;

        if let Err(error) = listener.set_nonblocking(true) {
            if let Err(cleanup_error) = fs::remove_file(&path) {
                warn!(%cleanup_error, "Failed to remove IPC socket after bind error");
            }
            return Err(error);
        }

        info!(path = %path.display(), "IPC server listening");

        Ok(Self {
            listener,
            _lock: lock,
            path,
            socket_id: (metadata.dev(), metadata.ino()),
            workers: Vec::new(),
            config,
            speech: Arc::new(SpeechShared::default()),
            speech_stop: Arc::new(AtomicBool::new(false)),
            speech_lifecycle: Vec::new(),
        })
    }

    pub(crate) fn start_speech(&mut self) -> io::Result<()> {
        self.speech_lifecycle = self
            .speech
            .start_lifecycle(&self.config.voice, Arc::clone(&self.speech_stop))?;
        Ok(())
    }

    pub fn poll(&mut self, started: Instant) -> io::Result<()> {
        self.reap_workers();

        match self.listener.accept() {
            Ok((mut stream, _)) => {
                if !same_user_peer(&stream, unsafe { libc::geteuid() }) {
                    return Ok(());
                }
                if self.workers.len() >= MAX_WORKERS {
                    // A disconnected busy client must not stop the server.
                    if let Err(error) = stream
                        .set_write_timeout(Some(Duration::from_secs(1)))
                        .and_then(|_| {
                            write_response(
                                &mut stream,
                                &Response::Error {
                                    message: String::from("Agent busy"),
                                },
                            )
                        })
                    {
                        warn!(%error, "Failed to reject busy IPC client");
                    }

                    return Ok(());
                }

                let config = Arc::clone(&self.config);
                let speech = Arc::clone(&self.speech);

                let worker = thread::Builder::new()
                    .name(String::from("dope-ipc"))
                    .spawn(move || {
                        if let Err(error) = handle_client(stream, started, config, speech) {
                            warn!(%error, "IPC client request failed");
                        }
                    })?;

                self.workers.push(worker);

                Ok(())
            }

            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),

            Err(error) => Err(error),
        }
    }

    fn reap_workers(&mut self) {
        let mut index = 0;

        while index < self.workers.len() {
            if self.workers[index].is_finished() {
                let worker = self.workers.swap_remove(index);

                if worker.join().is_err() {
                    warn!("IPC worker panicked");
                }
            } else {
                index += 1;
            }
        }
    }
}

/// The socket is private, and peer credentials are checked again on admission.
fn same_user_peer(stream: &UnixStream, expected_uid: libc::uid_t) -> bool {
    let mut credentials = std::mem::MaybeUninit::<libc::ucred>::uninit();
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            credentials.as_mut_ptr().cast(),
            &mut length,
        ) == 0
            && length as usize == std::mem::size_of::<libc::ucred>()
            && credentials.assume_init().uid == expected_uid
    }
}

fn peer_pid(stream: &UnixStream) -> io::Result<u32> {
    let mut credentials = std::mem::MaybeUninit::<libc::ucred>::uninit();
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            credentials.as_mut_ptr().cast(),
            &mut length,
        )
    };
    if result != 0 || length as usize != std::mem::size_of::<libc::ucred>() {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { credentials.assume_init() }.pid as u32)
}

/// A grounded stage ACK is accepted only from this running executable's
/// desktop process. This is a client-integrity check within the same user,
/// not a defense against an owner-controlled debugger or modified X11 server.
fn same_executable_peer(pid: u32) -> io::Result<()> {
    let ours = fs::metadata("/proc/self/exe")?;
    let theirs = fs::metadata(format!("/proc/{pid}/exe"))?;
    if (ours.dev(), ours.ino()) != (theirs.dev(), theirs.ino()) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Screen request requires this desktop executable",
        ));
    }
    Ok(())
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        // Wake queued model requests before joining workers; an active bounded
        // provider call still owns its lane until it returns.
        if let Err(error) = self.config.reasoning.shutdown() {
            warn!(%error, "Could not stop reasoning admission");
        }
        self.speech_stop.store(true, Ordering::Release);
        for worker in self.speech_lifecycle.drain(..) {
            if worker.join().is_err() {
                warn!("Speech lifecycle thread panicked during shutdown");
            }
        }
        // Wait for active client workers to finish.
        for worker in self.workers.drain(..) {
            if worker.join().is_err() {
                warn!("IPC worker panicked during shutdown");
            }
        }
        self.speech.stop_owned();

        // Only remove the socket this server created.
        match fs::symlink_metadata(&self.path) {
            Ok(metadata) if (metadata.dev(), metadata.ino()) == self.socket_id => {
                if let Err(error) = fs::remove_file(&self.path) {
                    warn!(%error, "Failed to remove IPC socket");
                }
            }
            Ok(_) => {
                warn!(path = %self.path.display(), "IPC socket path changed; leaving it in place")
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => warn!(%error, "Failed to inspect IPC socket during cleanup"),
        }
    }
}

fn project_registry(config: &AgentConfig) -> io::Result<Registry> {
    let home = config
        .memory_path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Agent home is missing"))?;
    Ok(Registry::new(home.to_path_buf()))
}

fn project_entry(registry: &Registry, project: projects::Project) -> io::Result<ProjectEntry> {
    let root = project
        .root
        .to_str()
        .ok_or_else(|| io::Error::other("Project root is not UTF-8"))?;
    let database = registry.database_path(&project.id)?;
    let database = database
        .to_str()
        .ok_or_else(|| io::Error::other("Project database path is not UTF-8"))?;
    Ok(ProjectEntry {
        id: project.id,
        name: project.name,
        root: root.into(),
        database_path: database.into(),
        active: project.active,
    })
}

fn project_confirmation(stream: &mut UnixStream, summary: &str) -> io::Result<()> {
    if approval(stream, summary)? {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Project change was not confirmed",
        ))
    }
}

/// Brain identity adds wire bytes to the ordinary bounded memory page. Keep
/// the complete scoped response within one IPC frame and preserve a cursor.
fn scoped_memory_page(
    brain: BrainId,
    epoch: u64,
    mut entries: Vec<crate::protocol::MemoryEntry>,
    mut next_before_id: Option<i64>,
) -> io::Result<Response> {
    loop {
        let page = Response::ScopedMemoryPage {
            brain: brain.clone(),
            epoch,
            entries: entries.clone(),
            next_before_id,
        };
        if serde_json::to_vec(&page).map_err(io::Error::other)?.len() < MAX_FRAME_BYTES {
            return Ok(page);
        }
        if entries.len() <= 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Scoped memory row exceeds IPC frame",
            ));
        }
        entries.pop();
        next_before_id = entries.last().map(|entry| entry.id);
    }
}

/// Management requests never select a project. Confirmation is completed
/// before taking the registry lock, then paths and metadata are revalidated.
fn handle_project_request(
    config: &AgentConfig,
    stream: &mut UnixStream,
    request: Request,
) -> io::Result<Response> {
    let registry = project_registry(config)?;
    match request {
        Request::ProjectList { after_id } => {
            let (projects, next_after_id, invalid_ids) = registry.list_page(after_id.as_deref())?;
            let entries = projects
                .into_iter()
                .map(|project| project_entry(&registry, project))
                .collect::<io::Result<Vec<_>>>()?;
            Ok(Response::ProjectPage {
                entries,
                next_after_id,
                invalid_ids,
            })
        }
        Request::ProjectCreate { name, root } => {
            projects::validate_name(&name)?;
            let root = projects::canonical_source(Path::new(&root))?;
            let before = fs::metadata(&root)?;
            let id = registry.new_id()?;
            let database = registry.database_path(&id)?;
            project_confirmation(
                stream,
                &format!(
                    "Create project '{name}' for {}. Selecting it later permits bounded reads under this folder; project memory persists at {} even if general memory is off",
                    root.display(),
                    database.display(),
                ),
            )?;
            let _lock = projects::MUTATION_LOCK
                .lock()
                .map_err(|_| io::Error::other("Project registry lock poisoned"))?;
            let after = fs::metadata(&root)?;
            if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
                return Err(io::Error::other("Project root changed during confirmation"));
            }
            let project = registry.create_existing_with_id(&name, &root, &id)?;
            Ok(Response::ProjectChanged {
                entry: project_entry(&registry, project)?,
            })
        }
        Request::ProjectCreateNew {
            name,
            parent,
            folder,
        } => {
            projects::validate_name(&name)?;
            projects::validate_folder(&folder)?;
            let parent = projects::canonical_source(Path::new(&parent))?;
            let before = fs::metadata(&parent)?;
            let id = registry.new_id()?;
            let database = registry.database_path(&id)?;
            project_confirmation(
                stream,
                &format!(
                    "Create folder {} and project '{name}'. Selecting it later permits bounded reads under that folder; project memory persists at {} even if general memory is off",
                    parent.join(&folder).display(),
                    database.display(),
                ),
            )?;
            let _lock = projects::MUTATION_LOCK
                .lock()
                .map_err(|_| io::Error::other("Project registry lock poisoned"))?;
            let after = fs::metadata(&parent)?;
            if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
                return Err(io::Error::other(
                    "Project parent changed during confirmation",
                ));
            }
            let project = registry.create_new_with_id(&name, &parent, &folder, &id)?;
            Ok(Response::ProjectChanged {
                entry: project_entry(&registry, project)?,
            })
        }
        Request::ProjectRename { id, name } => {
            let _lock = projects::MUTATION_LOCK
                .lock()
                .map_err(|_| io::Error::other("Project registry lock poisoned"))?;
            let project = registry.rename(&id, &name)?;
            config.brains.rename_active(&id, &project.name)?;
            Ok(Response::ProjectChanged {
                entry: project_entry(&registry, project)?,
            })
        }
        Request::ProjectRelink { id, root } => {
            let project = registry.read(&id)?;
            let root = projects::canonical_source(Path::new(&root))?;
            let before = fs::metadata(&root)?;
            project_confirmation(
                stream,
                &format!(
                    "Re-link project '{}' from {} to {}. A new folder-read confirmation is required on selection",
                    project.name,
                    project.root.display(),
                    root.display(),
                ),
            )?;
            let _lock = projects::MUTATION_LOCK
                .lock()
                .map_err(|_| io::Error::other("Project registry lock poisoned"))?;
            if registry.read(&id)? != project {
                return Err(io::Error::other("Project changed during confirmation"));
            }
            if config.brains.active_project_is(&id)? {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "Leave the active project before re-linking",
                ));
            }
            let after = fs::metadata(&root)?;
            if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
                return Err(io::Error::other("Project root changed during confirmation"));
            }
            let project = registry.relink(&id, &root)?;
            Ok(Response::ProjectChanged {
                entry: project_entry(&registry, project)?,
            })
        }
        Request::ProjectUnregister { id } => {
            let project = registry.read(&id)?;
            project_confirmation(
                stream,
                &format!(
                    "Unregister project '{}' ({}); its private brain and source folder remain",
                    project.name, project.id,
                ),
            )?;
            let _lock = projects::MUTATION_LOCK
                .lock()
                .map_err(|_| io::Error::other("Project registry lock poisoned"))?;
            if registry.read(&id)? != project {
                return Err(io::Error::other("Project changed during confirmation"));
            }
            if config.brains.active_project_is(&id)? {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "Leave the active project before unregistering",
                ));
            }
            let project = registry.set_active(&id, false)?;
            Ok(Response::ProjectChanged {
                entry: project_entry(&registry, project)?,
            })
        }
        Request::ProjectRestore { id } => {
            let _lock = projects::MUTATION_LOCK
                .lock()
                .map_err(|_| io::Error::other("Project registry lock poisoned"))?;
            let project = registry.set_active(&id, true)?;
            Ok(Response::ProjectChanged {
                entry: project_entry(&registry, project)?,
            })
        }
        Request::ProjectDeleteBrain { id } => {
            let project = registry.read(&id)?;
            let database = registry.database_path(&id)?;
            project_confirmation(
                stream,
                &format!(
                    "Delete inactive project '{}' and its private brain at {}; source folder {} remains. Backups may retain old records",
                    project.name,
                    database.display(),
                    project.root.display(),
                ),
            )?;
            let _lock = projects::MUTATION_LOCK
                .lock()
                .map_err(|_| io::Error::other("Project registry lock poisoned"))?;
            if registry.read(&id)? != project {
                return Err(io::Error::other("Project changed during confirmation"));
            }
            config.brains.release_inactive(&id)?;
            registry.delete_brain(&id)?;
            Ok(Response::ProjectDeleted { id })
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Not a project request",
        )),
    }
}

fn terminal_status_response(config: &AgentConfig) -> Response {
    match config.brains.terminal_status() {
        Ok((brain, epoch, root, enabled, sandbox)) => Response::TerminalStatus {
            brain,
            epoch,
            root: root.and_then(|path| path.to_str().map(str::to_owned)),
            enabled,
            sandbox,
        },
        Err(error) => Response::Error {
            message: error.to_string(),
        },
    }
}

fn handle_client(
    mut stream: UnixStream,
    started: Instant,
    config: Arc<AgentConfig>,
    speech: Arc<SpeechShared>,
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;

    let line = match read_frame(&stream) {
        Ok(line) => line,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ) =>
        {
            Vec::new()
        }
        Err(error) => return Err(error),
    };
    // Freeze the daemon's selected engine at request admission. The lease is
    // held through approval waits and final reply writing. Selection can only
    // advance after all such leases have settled.
    let decoded = serde_json::from_slice::<Request>(&line);
    let management = matches!(
        decoded.as_ref(),
        Ok(Request::ProjectList { .. }
            | Request::ProjectCreate { .. }
            | Request::ProjectCreateNew { .. }
            | Request::ProjectRename { .. }
            | Request::ProjectRelink { .. }
            | Request::ProjectUnregister { .. }
            | Request::ProjectRestore { .. }
            | Request::ProjectDeleteBrain { .. }
            | Request::ProjectSelect { .. }
            | Request::ProjectGeneral
            | Request::BrainStatus
            | Request::ChatSelect { .. }
            | Request::ChatDelete { .. }
            | Request::ChatRename { .. }
            | Request::ChatArchive { .. }
            | Request::ChatSavedMemory { .. }
            | Request::ChatClear { .. }
            | Request::PrivateChatClose
            | Request::TerminalStatus
            | Request::ProjectDocs { .. }
            | Request::ProjectKnowledgeRefresh { .. }
            | Request::TerminalChange { .. })
    );
    let private_request = matches!(
        decoded.as_ref(),
        Ok(Request::PrivateAsk { .. }
            | Request::PrivateAskStream { .. }
            | Request::ScopedAsk { private: true, .. }
            | Request::ScopedAskStream { private: true, .. })
    );
    let brain_lease = if line.ends_with(b"\n") && !management && decoded.is_ok() {
        match config.brains.admit() {
            Ok(mut lease) => {
                if private_request && let Err(error) = config.brains.bind_private_chat(&mut lease) {
                    return write_response(
                        &mut stream,
                        &Response::Error {
                            message: error.to_string(),
                        },
                    );
                }
                Some(lease)
            }
            Err(error) => {
                return write_response(
                    &mut stream,
                    &Response::Error {
                        message: error.to_string(),
                    },
                );
            }
        }
    } else {
        None
    };
    let expected_scope = match decoded.as_ref() {
        Ok(
            Request::ScopedAsk { brain, epoch, .. }
            | Request::ScopedAskStream { brain, epoch, .. }
            | Request::ScreenMonitorSet { brain, epoch, .. },
        ) => Some((brain, *epoch)),
        _ => None,
    };
    let expected_chat = match decoded.as_ref() {
        Ok(Request::ScopedAsk { chat, .. } | Request::ScopedAskStream { chat, .. }) => {
            chat.as_ref()
        }
        _ => None,
    };
    if expected_scope.is_some_and(|(brain, epoch)| {
        !brain_lease
            .as_ref()
            .is_some_and(|lease| &lease.id == brain && lease.epoch == epoch)
    }) {
        return write_response(
            &mut stream,
            &Response::Error {
                message: "Selected brain changed before this request; refresh and retry".into(),
            },
        );
    }
    if expected_chat.is_some_and(|chat| {
        !brain_lease
            .as_ref()
            .is_some_and(|lease| &lease.chat == chat)
    }) {
        return write_response(
            &mut stream,
            &Response::Error {
                message: "Selected chat changed before this request; refresh and retry".into(),
            },
        );
    }
    let selected_references = match decoded.as_ref() {
        Ok(
            Request::ScopedAsk {
                references,
                private,
                ..
            }
            | Request::ScopedAskStream {
                references,
                private,
                ..
            },
        ) => Some((references, *private)),
        _ => None,
    };
    if let Some((references, private)) = selected_references {
        if private && !references.is_empty() {
            return write_response(
                &mut stream,
                &Response::Error {
                    message: "Private turns cannot attach saved chat history".into(),
                },
            );
        }
        if !references.is_empty() {
            let lease = brain_lease
                .as_ref()
                .ok_or_else(|| io::Error::other("Brain lease missing"))?;
            if let Err(error) = lease
                .engine
                .lock()
                .map_err(|_| io::Error::other("Context engine lock poisoned"))?
                .selected_chat_turns(references)
            {
                return write_response(
                    &mut stream,
                    &Response::Error {
                        message: error.to_string(),
                    },
                );
            }
        }
    }
    let keyed_turn = match decoded.as_ref() {
        Ok(Request::ScopedAsk {
            turn_key: Some(key),
            prompt,
            private,
            ..
        }) => Some((key.as_str(), prompt.as_str(), *private, None)),
        Ok(Request::ScopedAskStream {
            turn_key: Some(key),
            prompt,
            private,
            turn_id,
            ..
        }) => Some((key.as_str(), prompt.as_str(), *private, Some(*turn_id))),
        _ => None,
    };
    let _turn_key_lease = if let Some((key, prompt, private, stream_id)) = keyed_turn {
        if private || !crate::context::engine::valid_turn_key(key) {
            return write_response(
                &mut stream,
                &Response::Error {
                    message: "Turn key is invalid for this request".into(),
                },
            );
        }
        let reservation = match TurnKeyLease::reserve(key) {
            Ok(reservation) => reservation,
            Err(error) => {
                return write_response(
                    &mut stream,
                    &Response::Error {
                        message: error.to_string(),
                    },
                );
            }
        };
        let lease = brain_lease
            .as_ref()
            .ok_or_else(|| io::Error::other("Brain lease missing"))?;
        let committed = lease
            .engine
            .lock()
            .map_err(|_| io::Error::other("Context engine lock poisoned"))?
            .committed_turn(key)?;
        if let Some((chat_id, exchange)) = committed {
            if chat_id != lease.chat.id || exchange.request != prompt {
                return write_response(
                    &mut stream,
                    &Response::Error {
                        message: "Turn key belongs to a different chat or request".into(),
                    },
                );
            }
            if let Some(turn_id) = stream_id {
                let next = Cell::new(0);
                stream_chunks(&mut stream, turn_id, &next, &exchange.answer, true)?;
                return stream_event(&mut stream, turn_id, &next, StreamEvent::Complete);
            }
            return write_response(
                &mut stream,
                &Response::Message {
                    text: exchange.answer,
                },
            );
        }
        Some(reservation)
    } else {
        None
    };
    if brain_lease
        .as_ref()
        .is_some_and(|lease| matches!(lease.id, BrainId::Project(_)) && lease.root_grant.is_none())
    {
        return write_response(
            &mut stream,
            &Response::Error {
                message: "Selected project has no confirmed root".into(),
            },
        );
    }
    if brain_lease
        .as_ref()
        .is_some_and(|lease| matches!(lease.id, BrainId::Project(_)))
        && matches!(
            decoded.as_ref(),
            Ok(Request::MemoryList { .. }
                | Request::MemoryDormantList { .. }
                | Request::MemorySearch { .. }
                | Request::MemoryDormantSearch { .. }
                | Request::MemoryInspect { .. }
                | Request::MemoryCorrect { .. }
                | Request::MemoryDelete { .. }
                | Request::MemoryDormantDelete { .. }
                | Request::MemoryClear
                | Request::MemoryDeleteAll { .. }
                | Request::MemoryReuse { .. })
        )
    {
        return write_response(
            &mut stream,
            &Response::Error {
                message: "Project memory requires a brain-qualified request".into(),
            },
        );
    }
    if brain_lease
        .as_ref()
        .is_some_and(|lease| matches!(lease.id, BrainId::Project(_)))
        && matches!(
            decoded.as_ref(),
            Ok(Request::ObservationChange {
                action: ObservationAction::Grant { .. }
                    | ObservationAction::Resume
                    | ObservationAction::StoreGrant { .. }
                    | ObservationAction::StoreResume,
                ..
            } | Request::GroundedAskStream { .. })
        )
    {
        return write_response(
            &mut stream,
            &Response::Error {
                message: "On-demand screen observation is unavailable in a selected project".into(),
            },
        );
    }
    if brain_lease
        .as_ref()
        .is_some_and(|lease| matches!(lease.id, BrainId::Project(_)))
        && matches!(
            decoded.as_ref(),
            Ok(Request::AskWithFile { .. }
                | Request::AskWithSelection {
                    read_path: Some(_),
                    ..
                }
                | Request::AskWithSelection {
                    write_path: Some(_),
                    ..
                }
                | Request::AskWithSelection {
                    image_path: Some(_),
                    ..
                }
                | Request::PrivateAsk {
                    read_path: Some(_),
                    ..
                }
                | Request::PrivateAsk {
                    write_path: Some(_),
                    ..
                }
                | Request::AskStream {
                    read_path: Some(_),
                    ..
                }
                | Request::AskStream {
                    write_path: Some(_),
                    ..
                }
                | Request::AskStream {
                    image_path: Some(_),
                    ..
                }
                | Request::PrivateAskStream {
                    read_path: Some(_),
                    ..
                }
                | Request::PrivateAskStream {
                    write_path: Some(_),
                    ..
                }
                | Request::ScopedAsk {
                    read_path: Some(_),
                    ..
                }
                | Request::ScopedAsk {
                    write_path: Some(_),
                    ..
                }
                | Request::ScopedAsk {
                    image_path: Some(_),
                    ..
                }
                | Request::ScopedAskStream {
                    read_path: Some(_),
                    ..
                }
                | Request::ScopedAskStream {
                    write_path: Some(_),
                    ..
                }
                | Request::ScopedAskStream {
                    image_path: Some(_),
                    ..
                })
        )
    {
        return write_response(
            &mut stream,
            &Response::Error {
                message: "Project turns use confirmed folder reads; exact file and image selections are unavailable".into(),
            },
        );
    }
    let mut selected_config = config.as_ref().clone();
    if let Some(lease) = &brain_lease {
        selected_config.engine = Arc::clone(&lease.engine);
        selected_config.admitted_chat = Some(lease.chat.clone());
        selected_config.admitted_turn_key = keyed_turn.map(|(key, _, _, _)| key.to_owned());
        selected_config.admitted_references = selected_references
            .map(|(references, _)| references.clone())
            .unwrap_or_default();
        selected_config.private_engine = lease.private_engine.clone();
        selected_config.workspace_grant = lease.root_grant.clone();
        selected_config.terminal_grant = lease.terminal_grant.clone();
        if matches!(lease.id, BrainId::Project(_)) {
            // A registered project explicitly owns durable memory even when
            // General was configured as transient.
            selected_config.memory_enabled = true;
        }
    }
    let config = Arc::new(selected_config);
    if let Some(lease) = &brain_lease
        && let Some(root) = &lease.root_grant
        && matches!(
            decoded.as_ref(),
            Ok(Request::MemoryListScoped { .. }
                | Request::MemorySearchScoped { .. }
                | Request::MemoryInspectScoped { .. }
                | Request::MemoryCorrectScoped { .. }
                | Request::MemoryDeleteScoped { .. })
        )
    {
        let freshness = lease
            .engine
            .lock()
            .map_err(|_| io::Error::other("Context engine lock poisoned"))?
            .recheck_project_sources(root);
        if let Err(error) = freshness {
            return write_response(
                &mut stream,
                &Response::Error {
                    message: format!("Project source freshness unavailable: {error}"),
                },
            );
        }
    }
    let mut ask_delivery_epoch = None;
    let response = if !line.ends_with(b"\n") || line.len() > MAX_FRAME_BYTES {
        Response::Error {
            message: String::from("Invalid or oversized request"),
        }
    } else {
        match decoded {
            Ok(Request::Ping) => Response::Pong,

            Ok(Request::Uptime) => {
                let seconds = started.elapsed().as_secs();

                Response::Uptime {
                    seconds,
                    formatted: format_uptime(seconds),
                }
            }

            Ok(Request::ObservationStatus) => match config.observation.lock() {
                Ok(mut policy) => match policy.status() {
                    Ok(status) => Response::ObservationStatus { status },
                    Err(error) => Response::Error {
                        message: error.to_string(),
                    },
                },
                Err(_) => Response::Error {
                    message: "Observation state unavailable".into(),
                },
            },

            Ok(Request::ScreenMonitorSet { enabled, .. }) => {
                match set_screen_monitor(&config, enabled) {
                    Ok(status) => Response::ObservationStatus { status },
                    Err(error) => Response::Error {
                        message: error.to_string(),
                    },
                }
            }

            Ok(Request::Models) => Response::Models {
                configured: config.model.clone(),
                available: crate::inference::models(&config),
            },

            Ok(Request::BrainStatus) => match config.brains.status() {
                Ok((brain, name, epoch, root)) => Response::BrainStatus {
                    read_granted: root.is_some(),
                    brain,
                    name,
                    root: root.and_then(|path| path.to_str().map(str::to_owned)),
                    epoch,
                },
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },

            Ok(Request::ChatStatus) => {
                let result = (|| -> io::Result<Response> {
                    let lease = brain_lease
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Chat scope unavailable"))?;
                    let engine = lease
                        .engine
                        .lock()
                        .map_err(|_| io::Error::other("Context engine lock poisoned"))?;
                    let (chat, chat_epoch) = engine.active_chat()?;
                    let usage = engine.transcript_usage()?;
                    let private_active = config.brains.private_chat_active()?;
                    Ok(Response::ChatStatus {
                        brain: lease.id.clone(),
                        brain_epoch: lease.epoch,
                        chat: chat.into(),
                        chat_epoch,
                        usage,
                        private_active,
                    })
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatList {
                brain,
                epoch,
                after_id,
                query,
            }) => {
                let result = (|| -> io::Result<Response> {
                    let lease = brain_lease
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Chat scope unavailable"))?;
                    if lease.id != brain || lease.epoch != epoch {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "Brain selection changed; refresh and retry",
                        ));
                    }
                    let (entries, next_after) = lease
                        .engine
                        .lock()
                        .map_err(|_| io::Error::other("Context engine lock poisoned"))?
                        .chat_page(after_id.as_deref(), query.as_deref())?;
                    Ok(Response::ChatPage {
                        brain,
                        brain_epoch: epoch,
                        entries: entries.into_iter().map(Into::into).collect(),
                        next_after,
                    })
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatTurns {
                brain,
                epoch,
                chat_id,
                before_id,
            }) => {
                let result = (|| -> io::Result<Response> {
                    let lease = brain_lease
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Chat scope unavailable"))?;
                    if lease.id != brain || lease.epoch != epoch {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "Brain selection changed; refresh and retry",
                        ));
                    }
                    let (entries, next_before) = lease
                        .engine
                        .lock()
                        .map_err(|_| io::Error::other("Context engine lock poisoned"))?
                        .chat_turn_page(&chat_id, before_id)?;
                    Ok(Response::ChatTurnPage {
                        brain,
                        brain_epoch: epoch,
                        chat_id,
                        entries,
                        next_before,
                    })
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatTurnText {
                brain,
                epoch,
                chat_id,
                exchange_id,
                revision,
                offset,
            }) => {
                let result = (|| -> io::Result<Response> {
                    let lease = brain_lease
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Chat scope unavailable"))?;
                    if lease.id != brain || lease.epoch != epoch {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "Brain selection changed; refresh the transcript",
                        ));
                    }
                    let (user, answer) = lease
                        .engine
                        .lock()
                        .map_err(|_| io::Error::other("Context engine lock poisoned"))?
                        .chat_turn_text(&chat_id, exchange_id, revision)?;
                    let user_bytes = user.len();
                    let transcript = user + &answer;
                    if offset > transcript.len() || !transcript.is_char_boundary(offset) {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "Invalid transcript chunk offset",
                        ));
                    }
                    // 512 source bytes fit the 4 KiB frame even when every
                    // character needs JSON escaping.
                    let mut end = (offset + 512).min(transcript.len());
                    while !transcript.is_char_boundary(end) {
                        end -= 1;
                    }
                    Ok(Response::ChatTurnTextChunk {
                        brain,
                        brain_epoch: epoch,
                        chat_id,
                        exchange_id,
                        revision,
                        offset,
                        user_bytes,
                        text: transcript[offset..end].to_owned(),
                        next_offset: (end < transcript.len()).then_some(end),
                    })
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatExportPreview {
                brain,
                epoch,
                chat_id,
                expected_chat_epoch,
                turns,
                include_tool_backed,
            }) => {
                let result = (|| -> io::Result<Response> {
                    let lease = brain_lease
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Chat scope unavailable"))?;
                    if lease.id != brain || lease.epoch != epoch {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "Brain selection changed; preview again",
                        ));
                    }
                    let engine = lease
                        .engine
                        .lock()
                        .map_err(|_| io::Error::other("Context engine lock poisoned"))?;
                    let exported_at = engine.export_timestamp()?;
                    let rendered = engine.render_chat_export(
                        &brain,
                        &chat_id,
                        expected_chat_epoch,
                        &turns,
                        include_tool_backed,
                        &exported_at,
                    )?;
                    let ticket = ChatExportTicket {
                        brain,
                        brain_epoch: epoch,
                        chat_id,
                        expected_chat_epoch,
                        turns,
                        include_tool_backed,
                        exported_at,
                        sha256: rendered.sha256,
                        bytes: rendered.markdown.len(),
                        included_turns: rendered.included_turns,
                        omitted_tool_backed: rendered.omitted_tool_backed,
                        omitted_ineligible: rendered.omitted_ineligible,
                        completeness: rendered.completeness,
                    };
                    Ok(Response::ChatExportPrepared { ticket })
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatExportRead { ticket, offset }) => {
                let result = (|| -> io::Result<Response> {
                    let lease = brain_lease
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Chat scope unavailable"))?;
                    if lease.id != ticket.brain || lease.epoch != ticket.brain_epoch {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "Brain selection changed; preview again",
                        ));
                    }
                    let engine = lease
                        .engine
                        .lock()
                        .map_err(|_| io::Error::other("Context engine lock poisoned"))?;
                    let rendered = verified_export(&engine, &ticket)?;
                    export_chunk(&rendered.markdown, offset)
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatExportSave { ticket, path }) => {
                let result = (|| -> io::Result<Response> {
                    let lease = brain_lease
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Chat scope unavailable"))?;
                    if lease.id != ticket.brain || lease.epoch != ticket.brain_epoch {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "Brain selection changed; preview again",
                        ));
                    }
                    // Keep the scoped lease and engine lock through publication;
                    // delete, rename and turns cannot pass the source recheck.
                    let engine = lease
                        .engine
                        .lock()
                        .map_err(|_| io::Error::other("Context engine lock poisoned"))?;
                    let rendered = verified_export(&engine, &ticket)?;
                    chat_export::save_markdown(Path::new(&path), &rendered.markdown)?;
                    Ok(Response::ChatExportSaved {
                        path,
                        bytes: rendered.markdown.len(),
                        sha256: rendered.sha256,
                    })
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatCreate {
                brain,
                epoch,
                title,
            }) => {
                let result = (|| -> io::Result<Response> {
                    let lease = brain_lease
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Chat scope unavailable"))?;
                    if lease.id != brain || lease.epoch != epoch {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "Brain selection changed; refresh and retry",
                        ));
                    }
                    let chat = lease
                        .engine
                        .lock()
                        .map_err(|_| io::Error::other("Context engine lock poisoned"))?
                        .create_chat(&title)?;
                    Ok(Response::ChatCreated {
                        brain,
                        brain_epoch: epoch,
                        chat: chat.into(),
                    })
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatSelect {
                brain,
                epoch,
                chat_id,
                expected_chat_epoch,
            }) => {
                let result = (|| -> io::Result<Response> {
                    let _waiting = config.brains.begin_chat_select()?;
                    // The selection is published only after every admitted
                    // request has finished its stream and approval exchange.
                    // An uncertain provider transport must remain Settling.
                    let deadline = Instant::now() + Duration::from_secs(30);
                    loop {
                        let settling = config.reasoning.status()?.lane
                            == crate::inference::coordinator::LaneState::Settling;
                        if !settling {
                            match config.brains.select_chat(
                                &brain,
                                epoch,
                                &chat_id,
                                expected_chat_epoch,
                            ) {
                                Ok((chat, chat_epoch, brain_epoch, usage)) => {
                                    return Ok(Response::ChatStatus {
                                        brain,
                                        brain_epoch,
                                        chat,
                                        chat_epoch,
                                        usage,
                                        private_active: config.brains.private_chat_active()?,
                                    });
                                }
                                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                                Err(error) => return Err(error),
                            }
                        }
                        if Instant::now() >= deadline {
                            return Err(io::Error::new(
                                io::ErrorKind::WouldBlock,
                                "Current turn or provider transport has not safely settled; chat is unchanged",
                            ));
                        }
                        thread::sleep(Duration::from_millis(20));
                    }
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatDelete {
                brain,
                epoch,
                chat_id,
                expected_chat_epoch,
                confirm_id,
            }) => {
                let result = (|| -> io::Result<Response> {
                    if chat_id != confirm_id {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "Exact chat ID confirmation is required for deletion",
                        ));
                    }
                    let _waiting = config.brains.begin_chat_select()?;
                    let deadline = Instant::now() + Duration::from_secs(30);
                    loop {
                        if config.reasoning.status()?.lane
                            != crate::inference::coordinator::LaneState::Settling
                        {
                            match config.brains.delete_chat(
                                &brain,
                                epoch,
                                &chat_id,
                                expected_chat_epoch,
                            ) {
                                Ok((chat, chat_epoch, brain_epoch, usage)) => {
                                    return Ok(Response::ChatStatus {
                                        brain,
                                        brain_epoch,
                                        chat,
                                        chat_epoch,
                                        usage,
                                        private_active: config.brains.private_chat_active()?,
                                    });
                                }
                                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                                Err(error) => return Err(error),
                            }
                        }
                        if Instant::now() >= deadline {
                            return Err(io::Error::new(
                                io::ErrorKind::WouldBlock,
                                "Current turn or provider transport has not safely settled; chat was not deleted",
                            ));
                        }
                        thread::sleep(Duration::from_millis(20));
                    }
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ChatRename {
                brain,
                epoch,
                chat_id,
                expected_chat_epoch,
                title,
            }) => wait_chat_change(&config, brain.clone(), |router| {
                router.rename_chat(&brain, epoch, &chat_id, expected_chat_epoch, &title)
            })
            .unwrap_or_else(|error| Response::Error {
                message: error.to_string(),
            }),

            Ok(Request::ChatArchive {
                brain,
                epoch,
                chat_id,
                expected_chat_epoch,
                archived,
            }) => wait_chat_change(&config, brain.clone(), |router| {
                router.archive_chat(&brain, epoch, &chat_id, expected_chat_epoch, archived)
            })
            .unwrap_or_else(|error| Response::Error {
                message: error.to_string(),
            }),

            Ok(Request::ChatSavedMemory {
                brain,
                epoch,
                chat_id,
                expected_chat_epoch,
                enabled,
            }) => wait_chat_change(&config, brain.clone(), |router| {
                router.set_chat_saved_memory(&brain, epoch, &chat_id, expected_chat_epoch, enabled)
            })
            .unwrap_or_else(|error| Response::Error {
                message: error.to_string(),
            }),

            Ok(Request::ChatClear {
                brain,
                epoch,
                chat_id,
                expected_chat_epoch,
            }) => wait_chat_change(&config, brain.clone(), |router| {
                router.clear_chat_context(&brain, epoch, &chat_id, expected_chat_epoch)
            })
            .unwrap_or_else(|error| Response::Error {
                message: error.to_string(),
            }),

            Ok(Request::PrivateChatClose) => match config.brains.close_private_chat() {
                Ok(()) => Response::Message {
                    text: "Private chat closed; its RAM history is gone".into(),
                },
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },

            Ok(Request::TerminalStatus) => terminal_status_response(&config),
            Ok(Request::TerminalChange {
                brain,
                epoch,
                enable,
            }) => {
                let result = (|| -> io::Result<Response> {
                    if enable {
                        let (current, current_epoch, root, _, _) =
                            config.brains.terminal_status()?;
                        if current != brain || current_epoch != epoch {
                            return Err(io::Error::new(
                                io::ErrorKind::PermissionDenied,
                                "Selected brain changed; refresh terminal status",
                            ));
                        }
                        let path = root.ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::PermissionDenied,
                                "Select a project with a read grant first",
                            )
                        })?;
                        if !approval(
                            &mut stream,
                            &format!(
                                "Enable Terminal Diagnostics for project {:?} at {} with a read-only, offline sandbox? Each exact diagnostic still needs separate approval",
                                brain,
                                path.display()
                            ),
                        )? {
                            return Err(io::Error::new(
                                io::ErrorKind::PermissionDenied,
                                "Terminal opt-in was denied or expired",
                            ));
                        }
                        config.brains.enable_terminal(&brain, epoch)?;
                    } else {
                        config.brains.revoke_terminal(&brain, epoch)?;
                    }
                    Ok(terminal_status_response(&config))
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ProjectDocs { brain, epoch }) => {
                let result = (|| -> io::Result<Response> {
                    let root = config.brains.document_snapshot(&brain, epoch)?;
                    let map = projects::docs::discover(&root, || {
                        config.brains.check_document_scan(&brain, epoch)
                    })?;
                    Ok(Response::ProjectDocs {
                        brain,
                        epoch,
                        entries: map
                            .documents
                            .into_iter()
                            .map(|doc| ProjectDocEntry {
                                path: doc.path,
                                size: doc.size,
                                truncated: doc.truncated,
                            })
                            .collect(),
                        unavailable: map.unavailable.len(),
                        skipped: map.skipped,
                        truncated: map.truncated,
                    })
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ProjectKnowledgeStatus { brain, epoch }) => {
                let result = (|| -> io::Result<Response> {
                    let lease = brain_lease
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Project scope unavailable"))?;
                    if lease.id != brain
                        || lease.epoch != epoch
                        || !matches!(brain, BrainId::Project(_))
                    {
                        return Err(io::Error::other(
                            "Project scope changed; refresh the selected brain",
                        ));
                    }
                    let root = lease
                        .root_grant
                        .as_ref()
                        .ok_or_else(|| io::Error::other("Project root unavailable"))?;
                    config
                        .engine
                        .lock()
                        .map_err(|_| io::Error::other("Context engine lock poisoned"))?
                        .recheck_project_sources(root)?;
                    let (active, current_epoch, status) = config.brains.refresh_status()?;
                    if active != brain || current_epoch != epoch {
                        return Err(io::Error::other("Project scope changed"));
                    }
                    let mut response = Response::ProjectKnowledgeStatus {
                        brain,
                        epoch,
                        phase: status.phase,
                        processed: status.processed,
                        pending: status.pending,
                        error: status
                            .error
                            .map(|message| message.chars().take(256).collect()),
                        facts: crate::inference::project_fact_previews(&config)?,
                    };
                    // Do not split a citation or claim at the IPC frame
                    // boundary. The full entry remains available in Memory.
                    while serde_json::to_vec(&response)
                        .map_err(io::Error::other)?
                        .len()
                        >= MAX_FRAME_BYTES
                    {
                        if let Response::ProjectKnowledgeStatus { facts, .. } = &mut response
                            && facts.pop().is_some()
                        {
                            continue;
                        }
                        return Err(io::Error::other(
                            "Project knowledge status exceeds IPC limit",
                        ));
                    }
                    Ok(response)
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }

            Ok(Request::ProjectKnowledgeRefresh { brain, epoch }) => {
                match config.brains.queue_project_refresh(&brain, epoch) {
                    Ok(generation) => Response::ProjectKnowledgeRefreshQueued {
                        brain,
                        epoch,
                        generation,
                    },
                    Err(error) => Response::Error {
                        message: error.to_string(),
                    },
                }
            }

            Ok(Request::ProjectSelect { id }) => {
                let result = (|| -> io::Result<Response> {
                    let registry = project_registry(&config)?;
                    let project = registry.read(&id)?;
                    if !project.active {
                        return Err(io::Error::other("Project is inactive"));
                    }
                    let root = projects::canonical_source(&project.root)?;
                    if root != project.root {
                        return Err(io::Error::other("Project root changed since registration"));
                    }
                    project_confirmation(
                        &mut stream,
                        &format!(
                            "Select project '{}' at {}? This grants bounded on-demand reads of regular files under this folder, including hidden files that may contain secrets. Eligible documentation may be read automatically and concise, unverified source-derived facts stored in this project's private brain. Terminal Diagnostics will be ready if its offline, read-only OS sandbox passes preflight; every exact command still needs separate approval. This does not grant writes or screen access",
                            project.name,
                            root.display(),
                        ),
                    )?;
                    let _lock = projects::MUTATION_LOCK
                        .lock()
                        .map_err(|_| io::Error::other("Project registry lock poisoned"))?;
                    if registry.read(&id)? != project {
                        return Err(io::Error::other("Project changed during confirmation"));
                    }
                    config.brains.select_project(&registry, &id)?;
                    let (brain, name, epoch, root) = config.brains.status()?;
                    Ok(Response::BrainStatus {
                        brain,
                        name,
                        epoch,
                        read_granted: true,
                        root: root.and_then(|path| path.to_str().map(str::to_owned)),
                    })
                })();
                result.unwrap_or_else(|error| Response::Error {
                    message: error.to_string(),
                })
            }
            Ok(Request::ProjectGeneral) => {
                let changed = (|| -> io::Result<u64> {
                    let _lock = projects::MUTATION_LOCK
                        .lock()
                        .map_err(|_| io::Error::other("Project registry lock poisoned"))?;
                    config.brains.select_general()
                })();
                match changed {
                    Ok(epoch) => Response::BrainStatus {
                        brain: BrainId::General,
                        name: "Dope Agent".into(),
                        root: None,
                        epoch,
                        read_granted: false,
                    },
                    Err(error) => Response::Error {
                        message: error.to_string(),
                    },
                }
            }

            Ok(
                request @ (Request::ProjectList { .. }
                | Request::ProjectCreate { .. }
                | Request::ProjectCreateNew { .. }
                | Request::ProjectRename { .. }
                | Request::ProjectRelink { .. }
                | Request::ProjectUnregister { .. }
                | Request::ProjectRestore { .. }
                | Request::ProjectDeleteBrain { .. }),
            ) => match handle_project_request(&config, &mut stream, request) {
                Ok(response) => response,
                Err(error) => Response::Error {
                    message: format!("Project operation failed: {error}"),
                },
            },

            Ok(Request::ObservationChange {
                expected_epoch,
                action,
            }) => {
                // Do not hold the policy lock while waiting for the owner's confirmation.
                let approved = match &action {
                    ObservationAction::Grant { scope, excluded_apps, seconds } => approval(
                        &mut stream,
                        &format!(
                            "Allow on-demand screen observation of {scope:?} for {seconds} seconds; excluded apps: {}",
                            if excluded_apps.is_empty() { "none".to_owned() } else { excluded_apps.join(", ") }
                        ),
                    ).unwrap_or(false),
                    ObservationAction::StoreGrant { scope, seconds } => approval(
                        &mut stream,
                        &format!("Separately allow future minimized screen interpretations from {scope:?} to be saved for up to {seconds} seconds while capture and general memory remain enabled. Existing records require Forget to remove."),
                    ).unwrap_or(false),
                    _ => true,
                };
                if !approved {
                    Response::Error {
                        message: "Observation grant not approved".into(),
                    }
                } else {
                    // Identity discovery follows confirmation but precedes the
                    // policy lock. A concurrent state change still fails the
                    // expected-epoch check under that lock.
                    let identity = match &action {
                        ObservationAction::Grant {
                            scope: crate::protocol::ObservationScope::Window { id },
                            excluded_apps,
                            ..
                        } => Some(config.screen_source.identify(*id, excluded_apps)),
                        _ => None,
                    };
                    if let Some(Err(error)) = &identity {
                        return write_response(
                            &mut stream,
                            &Response::Error {
                                message: error.to_string(),
                            },
                        );
                    }
                    let changed = (|| {
                        // The delivery fence closes the final answer window.
                        // Native identity lookup and approval finished above.
                        let _emission = config
                            .emission_fence
                            .lock()
                            .map_err(|_| io::Error::other("Answer emission state poisoned"))?;
                        let mut policy = config
                            .observation
                            .lock()
                            .map_err(|_| io::Error::other("Observation state unavailable"))?;
                        let revoked_monitor = matches!(action, ObservationAction::Revoke);
                        policy.change(expected_epoch, action)?;
                        if revoked_monitor {
                            config
                                .screen_monitor_enabled
                                .store(false, Ordering::Release);
                        }
                        if let Some(Ok(identity)) = identity {
                            policy.bind_window(identity)?;
                        }
                        policy.status()
                    })();
                    match changed {
                        Ok(status) => Response::ObservationStatus { status },
                        Err(error) => Response::Error {
                            message: error.to_string(),
                        },
                    }
                }
            }

            Ok(Request::CancelTurn { turn_id }) => Response::TurnStatus {
                turn_id,
                state: crate::inference::cancel_turn(turn_id),
            },

            Ok(Request::TurnStatus { turn_id }) => Response::TurnStatus {
                turn_id,
                state: crate::inference::turn_status(turn_id),
            },

            Ok(Request::ReasoningStatus) => match config.reasoning.status() {
                Ok(status) => Response::ReasoningStatus {
                    lane: status.lane.label().into(),
                    interactive_waiting: status.interactive_waiting,
                    observation_waiting: status.observation_waiting,
                    consolidation_waiting: status.consolidation_waiting,
                    longest_wait_ms: status.longest_wait.as_millis().min(u128::from(u64::MAX))
                        as u64,
                },
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },

            Ok(Request::SpeechStatus) => {
                let managed_stt = config.voice.enabled() && config.voice.managed_stt();
                let managed_tts = config.voice.enabled() && config.voice.managed_tts();
                let (stt, tts) = speech.status(config.voice.enabled(), managed_stt, managed_tts);
                Response::SpeechStatus {
                    configured: config.voice.enabled(),
                    backend: if config.voice.enabled() {
                        match (managed_stt, managed_tts) {
                            (true, true) => "moonshine-native + pocket-native",
                            (true, false) => "moonshine-native + voice-lab TTS",
                            (false, true) => "voice-lab STT + pocket-native",
                            (false, false) => "voice-lab",
                        }
                    } else {
                        "disabled"
                    }
                    .into(),
                    description: format!(
                        "{} STT: {:?}{}. TTS: {:?}{}.",
                        config.voice.capability_report(),
                        stt.state,
                        stt.reason
                            .as_deref()
                            .map(|r| format!(" ({r})"))
                            .unwrap_or_default(),
                        tts.state,
                        tts.reason
                            .as_deref()
                            .map(|r| format!(" ({r})"))
                            .unwrap_or_default()
                    ),
                    observed_reachable: None,
                    observed_loaded: None,
                    stt,
                    tts,
                }
            }

            Ok(Request::SpeechCancel { kind, id }) => {
                if id == 0 {
                    Response::SpeechError {
                        kind,
                        id,
                        message: "Invalid speech ID".into(),
                    }
                } else {
                    speech.cancel(kind, id);
                    Response::SpeechCancelled { kind, id }
                }
            }

            Ok(Request::SpeechTranscribe {
                utterance_id,
                wav_bytes,
            }) => {
                return crate::speech_ipc::serve_transcribe(
                    &mut stream,
                    &config.voice,
                    &speech,
                    utterance_id,
                    wav_bytes,
                );
            }

            Ok(Request::SpeechSynthesize {
                turn_id,
                phrase_id,
                text,
            }) => {
                return crate::speech_ipc::serve_synthesize(
                    &mut stream,
                    &config.voice,
                    &speech,
                    turn_id,
                    phrase_id,
                    &text,
                );
            }

            Ok(Request::Ask { prompt }) => match crate::inference::ask_selected_outcome(
                config.as_ref(),
                &prompt,
                None,
                None,
                &mut |summary| approval(&mut stream, summary),
            ) {
                Ok(reply) => {
                    ask_delivery_epoch = Some(reply.authority_epoch);
                    Response::Message { text: reply.text }
                }

                Err(error) => Response::Error {
                    message: format!("LLM request failed: {error}"),
                },
            },

            Ok(Request::ScopedAsk {
                prompt,
                read_path,
                write_path,
                model,
                image_path,
                private,
                ..
            }) => {
                let selection = crate::inference::TurnSelection {
                    read_path: read_path.as_deref().map(Path::new),
                    write_path: write_path.as_deref().map(Path::new),
                    model: model.as_deref(),
                    image_path: image_path.as_deref().map(Path::new),
                };
                let reply = if private {
                    if model.is_some() || image_path.is_some() {
                        Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "Private turns cannot select a model or image",
                        )
                        .into())
                    } else {
                        crate::inference::ask_private_outcome(
                            &config,
                            &prompt,
                            selection.read_path,
                            selection.write_path,
                            &mut |summary| approval(&mut stream, summary),
                        )
                    }
                } else {
                    crate::inference::ask_selected_context_outcome(
                        &config,
                        &prompt,
                        selection,
                        &mut |summary| approval(&mut stream, summary),
                    )
                };
                match reply {
                    Ok(reply) => {
                        ask_delivery_epoch = Some(reply.authority_epoch);
                        Response::Message { text: reply.text }
                    }
                    Err(error) => Response::Error {
                        message: format!("Agent request failed: {error}"),
                    },
                }
            }

            Ok(Request::ScopedAskStream {
                turn_id,
                prompt,
                read_path,
                write_path,
                model,
                image_path,
                private,
                ..
            }) => {
                if turn_id == 0 || (private && (model.is_some() || image_path.is_some())) {
                    Response::Error {
                        message: "Invalid scoped stream request".into(),
                    }
                } else {
                    stream.set_write_timeout(Some(Duration::from_secs(60)))?;
                    return stream_ask(
                        &mut stream,
                        &config,
                        turn_id,
                        &prompt,
                        crate::inference::TurnSelection {
                            read_path: read_path.as_deref().map(Path::new),
                            write_path: write_path.as_deref().map(Path::new),
                            model: model.as_deref(),
                            image_path: image_path.as_deref().map(Path::new),
                        },
                        private,
                        crate::inference::provisional::ENABLED
                            && matches!(config.brains.status(), Ok((BrainId::Project(_), _, _, _)))
                            && model.is_none()
                            && image_path.is_none(),
                    );
                }
            }

            Ok(Request::AskWithFile { prompt, path }) => {
                match crate::inference::ask_selected_outcome(
                    &config,
                    &prompt,
                    Some(Path::new(&path)),
                    None,
                    &mut |summary| approval(&mut stream, summary),
                ) {
                    Ok(reply) => {
                        ask_delivery_epoch = Some(reply.authority_epoch);
                        Response::Message { text: reply.text }
                    }

                    Err(error) => Response::Error {
                        message: format!("Agent request failed: {error}"),
                    },
                }
            }

            Ok(Request::AskWithSelection {
                prompt,
                read_path,
                write_path,
                model,
                image_path,
            }) => {
                match crate::inference::ask_selected_context_outcome(
                    &config,
                    &prompt,
                    crate::inference::TurnSelection {
                        read_path: read_path.as_deref().map(Path::new),
                        write_path: write_path.as_deref().map(Path::new),
                        model: model.as_deref(),
                        image_path: image_path.as_deref().map(Path::new),
                    },
                    &mut |summary| approval(&mut stream, summary),
                ) {
                    Ok(reply) => {
                        ask_delivery_epoch = Some(reply.authority_epoch);
                        Response::Message { text: reply.text }
                    }
                    Err(error) => Response::Error {
                        message: format!("Agent request failed: {error}"),
                    },
                }
            }

            Ok(Request::PrivateAsk {
                prompt,
                read_path,
                write_path,
            }) => {
                match crate::inference::ask_private_outcome(
                    &config,
                    &prompt,
                    read_path.as_deref().map(Path::new),
                    write_path.as_deref().map(Path::new),
                    &mut |summary| approval(&mut stream, summary),
                ) {
                    Ok(reply) => {
                        ask_delivery_epoch = Some(reply.authority_epoch);
                        Response::Message { text: reply.text }
                    }
                    Err(error) => Response::Error {
                        message: format!("Private request failed: {error}"),
                    },
                }
            }

            Ok(Request::AskStream {
                turn_id,
                prompt,
                read_path,
                write_path,
                model,
                image_path,
            }) => {
                if turn_id == 0 {
                    Response::Error {
                        message: "Invalid stream turn ID".into(),
                    }
                } else {
                    stream.set_write_timeout(Some(Duration::from_secs(60)))?;
                    return stream_ask(
                        &mut stream,
                        &config,
                        turn_id,
                        &prompt,
                        crate::inference::TurnSelection {
                            read_path: read_path.as_deref().map(Path::new),
                            write_path: write_path.as_deref().map(Path::new),
                            model: model.as_deref(),
                            image_path: image_path.as_deref().map(Path::new),
                        },
                        false,
                        false,
                    );
                }
            }

            Ok(Request::GroundedAskStream {
                turn_id,
                prompt,
                scope,
                expected_epoch,
                foreground_window,
            }) => {
                if turn_id == 0 {
                    Response::Error {
                        message: "Invalid stream turn ID".into(),
                    }
                } else {
                    stream.set_write_timeout(Some(Duration::from_secs(60)))?;
                    return stream_grounded(
                        &mut stream,
                        &config,
                        turn_id,
                        &prompt,
                        scope,
                        expected_epoch,
                        foreground_window,
                    );
                }
            }

            Ok(Request::PrivateAskStream {
                turn_id,
                prompt,
                read_path,
                write_path,
            }) => {
                if turn_id == 0 {
                    Response::Error {
                        message: "Invalid stream turn ID".into(),
                    }
                } else {
                    stream.set_write_timeout(Some(Duration::from_secs(60)))?;
                    return stream_ask(
                        &mut stream,
                        &config,
                        turn_id,
                        &prompt,
                        crate::inference::TurnSelection {
                            read_path: read_path.as_deref().map(Path::new),
                            write_path: write_path.as_deref().map(Path::new),
                            ..Default::default()
                        },
                        true,
                        false,
                    );
                }
            }

            Ok(Request::MemoryList { before_id }) => {
                match crate::inference::memory_list(&config, before_id) {
                    Ok(response) => response,
                    Err(error) => Response::Error {
                        message: format!("Memory list failed: {error}"),
                    },
                }
            }

            Ok(Request::MemoryListScoped {
                brain,
                epoch,
                before_id,
            }) => {
                if !brain_lease
                    .as_ref()
                    .is_some_and(|lease| lease.id == brain && lease.epoch == epoch)
                {
                    Response::Error {
                        message: "Memory scope changed; refresh the selected brain".into(),
                    }
                } else {
                    match crate::inference::memory_list(&config, before_id) {
                        Ok(Response::MemoryPage {
                            entries,
                            next_before_id,
                        }) => match scoped_memory_page(brain, epoch, entries, next_before_id) {
                            Ok(page) => page,
                            Err(error) => Response::Error {
                                message: error.to_string(),
                            },
                        },
                        Ok(_) => Response::Error {
                            message: "Unexpected memory page".into(),
                        },
                        Err(error) => Response::Error {
                            message: format!("Memory list failed: {error}"),
                        },
                    }
                }
            }

            Ok(Request::MemorySearchScoped {
                brain,
                epoch,
                query,
            }) => {
                if !brain_lease
                    .as_ref()
                    .is_some_and(|lease| lease.id == brain && lease.epoch == epoch)
                {
                    Response::Error {
                        message: "Memory scope changed; refresh the selected brain".into(),
                    }
                } else {
                    match crate::inference::memory_search(&config, &query) {
                        Ok(Response::MemoryPage { entries, .. }) => {
                            match scoped_memory_page(brain, epoch, entries, None) {
                                Ok(page) => page,
                                Err(error) => Response::Error {
                                    message: error.to_string(),
                                },
                            }
                        }
                        Ok(_) => Response::Error {
                            message: "Unexpected memory search response".into(),
                        },
                        Err(error) => Response::Error {
                            message: format!("Memory search failed: {error}"),
                        },
                    }
                }
            }

            Ok(Request::MemoryInspectScoped { brain, epoch, id }) => {
                if !brain_lease
                    .as_ref()
                    .is_some_and(|lease| lease.id == brain && lease.epoch == epoch)
                {
                    Response::Error {
                        message: "Memory scope changed; refresh the selected brain".into(),
                    }
                } else {
                    match crate::inference::memory_inspect(&config, id, false) {
                        Ok(Response::MemoryDetail { entry }) => Response::ScopedMemoryDetail {
                            brain,
                            epoch,
                            entry,
                        },
                        Ok(_) => Response::Error {
                            message: "Unexpected memory detail".into(),
                        },
                        Err(error) => Response::Error {
                            message: format!("Memory inspection failed: {error}"),
                        },
                    }
                }
            }

            Ok(Request::MemoryCorrectScoped {
                brain,
                epoch,
                source_id,
                expected_revision,
                claim,
            }) => {
                if !brain_lease
                    .as_ref()
                    .is_some_and(|lease| lease.id == brain && lease.epoch == epoch)
                {
                    Response::Error {
                        message: "Memory scope changed; refresh the selected brain".into(),
                    }
                } else {
                    match crate::inference::memory_correct(
                        &config,
                        source_id,
                        expected_revision,
                        &claim,
                    ) {
                        Ok(Response::MemoryCorrected {
                            source_id,
                            id,
                            revision,
                        }) => Response::ScopedMemoryCorrected {
                            brain,
                            epoch,
                            source_id,
                            id,
                            revision,
                        },
                        Ok(_) => Response::Error {
                            message: "Unexpected memory correction response".into(),
                        },
                        Err(error) => Response::Error {
                            message: format!("Memory correction failed: {error}"),
                        },
                    }
                }
            }

            Ok(Request::LearningRecord {
                brain,
                epoch,
                kind,
                source_id,
                source_revision,
                text,
            }) => {
                if !matches!(brain, BrainId::Project(_))
                    || !brain_lease
                        .as_ref()
                        .is_some_and(|lease| lease.id == brain && lease.epoch == epoch)
                {
                    Response::Error {
                        message: "Learning scope changed; select the project again".into(),
                    }
                } else {
                    match crate::inference::learning_record(
                        &config,
                        kind,
                        source_id,
                        source_revision,
                        &text,
                    ) {
                        Ok(id) => Response::LearningRecorded { brain, epoch, id },
                        Err(error) => Response::Error {
                            message: format!("Learning record failed: {error}"),
                        },
                    }
                }
            }

            Ok(Request::MemoryDormantList { before_id }) => {
                match crate::inference::memory_list_at(&config, before_id, true) {
                    Ok(response) => response,
                    Err(error) => Response::Error {
                        message: format!("Dormant memory list failed: {error}"),
                    },
                }
            }

            Ok(Request::MemorySearch { query }) => {
                match crate::inference::memory_search(&config, &query) {
                    Ok(response) => response,
                    Err(error) => Response::Error {
                        message: format!("Memory search failed: {error}"),
                    },
                }
            }

            Ok(Request::MemoryDormantSearch { query }) => {
                match crate::inference::memory_search_at(&config, &query, true) {
                    Ok(response) => response,
                    Err(error) => Response::Error {
                        message: format!("Dormant memory search failed: {error}"),
                    },
                }
            }

            Ok(Request::MemoryInspect { id, target }) => {
                match crate::inference::memory_inspect(&config, id, target == MemoryTarget::Dormant)
                {
                    Ok(response) => response,
                    Err(error) => Response::Error {
                        message: format!("Memory inspection failed: {error}"),
                    },
                }
            }

            Ok(Request::MemoryCorrect {
                source_id,
                expected_revision,
                claim,
            }) => {
                match crate::inference::memory_correct(
                    &config,
                    source_id,
                    expected_revision,
                    &claim,
                ) {
                    Ok(response) => response,
                    Err(error) => Response::Error {
                        message: format!("Memory correction failed: {error}"),
                    },
                }
            }

            Ok(Request::MemoryDelete { id }) => {
                if id <= 0 {
                    Response::Error {
                        message: "Memory ID must be positive".into(),
                    }
                } else {
                    match approval(&mut stream, &format!("Forget context document #{id}")) {
                        Ok(true) => match crate::inference::memory_delete(&config, id) {
                            Ok(response) => response,
                            Err(error) => Response::Error {
                                message: format!("Memory delete failed: {error}"),
                            },
                        },
                        Ok(false) => Response::Error {
                            message: "Context forget cancelled".into(),
                        },
                        Err(error) => Response::Error {
                            message: format!("Context forget not approved: {error}"),
                        },
                    }
                }
            }

            Ok(Request::MemoryDeleteScoped {
                brain,
                epoch,
                id,
                expected_revision,
            }) => {
                if id <= 0 {
                    Response::Error {
                        message: "Memory ID must be positive".into(),
                    }
                } else if !brain_lease
                    .as_ref()
                    .is_some_and(|lease| lease.id == brain && lease.epoch == epoch)
                {
                    Response::Error {
                        message: "Memory scope changed; refresh the selected brain".into(),
                    }
                } else {
                    let summary = format!(
                        "Forget context document #{id} in {brain:?} at scope epoch {epoch}"
                    );
                    match approval(&mut stream, &summary) {
                        Ok(true) => match crate::inference::memory_delete_scoped(
                            &config,
                            id,
                            expected_revision,
                        ) {
                            Ok(Response::MemoryDeleted { id }) => {
                                Response::ScopedMemoryDeleted { brain, epoch, id }
                            }
                            Ok(_) => Response::Error {
                                message: "Unexpected memory delete result".into(),
                            },
                            Err(error) => Response::Error {
                                message: format!("Memory delete failed: {error}"),
                            },
                        },
                        Ok(false) => Response::Error {
                            message: "Context forget cancelled".into(),
                        },
                        Err(error) => Response::Error {
                            message: format!("Context forget not approved: {error}"),
                        },
                    }
                }
            }

            Ok(Request::MemoryDormantDelete { id }) => {
                if id <= 0 {
                    Response::Error {
                        message: "Memory ID must be positive".into(),
                    }
                } else {
                    match approval(
                        &mut stream,
                        &format!("Forget dormant context document #{id}"),
                    ) {
                        Ok(true) => match crate::inference::memory_delete_at(&config, id, true) {
                            Ok(response) => response,
                            Err(error) => Response::Error {
                                message: format!("Dormant memory delete failed: {error}"),
                            },
                        },
                        Ok(false) => Response::Error {
                            message: "Dormant context forget cancelled".into(),
                        },
                        Err(error) => Response::Error {
                            message: format!("Dormant context forget not approved: {error}"),
                        },
                    }
                }
            }

            Ok(Request::MemoryClear) => {
                match approval(
                    &mut stream,
                    "Clear active working context; stored documents remain available for explicit topic recall",
                ) {
                    Ok(true) => match crate::inference::memory_clear(&config) {
                        Ok(response) => response,
                        Err(error) => Response::Error {
                            message: format!("Context clear failed: {error}"),
                        },
                    },
                    Ok(false) => Response::Error {
                        message: "Context clear cancelled".into(),
                    },
                    Err(error) => Response::Error {
                        message: format!("Context clear not approved: {error}"),
                    },
                }
            }

            Ok(Request::MemoryDeleteAll { target }) => {
                let summary = match target {
                    MemoryTarget::Active => "Delete all active context documents and indexes",
                    MemoryTarget::Dormant => "Delete all dormant memory.db documents and indexes",
                };
                match approval(&mut stream, summary) {
                    Ok(true) => match crate::inference::memory_delete_all(
                        &config,
                        target == MemoryTarget::Dormant,
                    ) {
                        Ok(response) => response,
                        Err(error) => Response::Error {
                            message: format!("Delete all failed: {error}"),
                        },
                    },
                    Ok(false) => Response::Error {
                        message: "Delete all cancelled".into(),
                    },
                    Err(error) => Response::Error {
                        message: format!("Delete all not approved: {error}"),
                    },
                }
            }

            Ok(Request::MemoryReuse {
                id,
                expected_revision,
                expected_epoch,
            }) => {
                let detail = crate::inference::memory_inspect(&config, id, false);
                match detail {
                    Ok(Response::MemoryDetail { entry })
                        if entry.kind == "observation"
                            && entry.uncertainty == "uncertain_visual"
                            && entry.revision == expected_revision =>
                    {
                        let summary = format!(
                            "Select prior uncertain observation #{id} r{expected_revision}; {}. Reuse only for this live window and storage grant. Original origin remains unchanged",
                            entry.provenance,
                        );
                        match approval(&mut stream, &summary) {
                            Ok(true) => match crate::inference::memory_reuse(
                                &config,
                                id,
                                expected_revision,
                                expected_epoch,
                            ) {
                                Ok(response) => response,
                                Err(error) => Response::Error {
                                    message: format!("Observation reuse failed: {error}"),
                                },
                            },
                            Ok(false) => Response::Error {
                                message: "Observation reuse cancelled".into(),
                            },
                            Err(error) => Response::Error {
                                message: format!("Observation reuse not approved: {error}"),
                            },
                        }
                    }
                    Ok(_) => Response::Error {
                        message: "Only an exact uncertain observation revision can be selected"
                            .into(),
                    },
                    Err(error) => Response::Error {
                        message: format!("Observation reuse failed: {error}"),
                    },
                }
            }

            Err(error) => Response::Error {
                message: format!("Invalid request: {error}"),
            },
        }
    };

    if let Some(epoch) = ask_delivery_epoch {
        match crate::inference::deliver_ask_if_current(&config, epoch, || {
            if let Some(grant) = &config.terminal_grant {
                return grant
                    .with_current(&config.brains, || write_response(&mut stream, &response));
            }
            write_response(&mut stream, &response)
        }) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => write_response(
                &mut stream,
                &Response::Error {
                    message: format!("Agent request cancelled: {error}"),
                },
            ),
            result => result,
        }
    } else {
        write_response(&mut stream, &response)
    }
}

fn stream_event(
    stream: &mut UnixStream,
    turn_id: u64,
    next: &Cell<u64>,
    event: StreamEvent,
) -> io::Result<()> {
    let event_id = next
        .get()
        .checked_add(1)
        .ok_or_else(|| io::Error::other("Stream event ID overflow"))?;
    next.set(event_id);
    write_response(
        stream,
        &Response::Stream {
            turn_id,
            event_id,
            event,
        },
    )
}

fn stream_chunks(
    stream: &mut UnixStream,
    turn_id: u64,
    next: &Cell<u64>,
    text: &str,
    final_text: bool,
) -> io::Result<()> {
    let mut remaining = text;
    while !remaining.is_empty() {
        let mut end = remaining.len().min(512);
        while !remaining.is_char_boundary(end) {
            end -= 1;
        }
        let (chunk, rest) = remaining.split_at(end);
        let event = if final_text {
            StreamEvent::FinalChunk { text: chunk.into() }
        } else {
            StreamEvent::Delta { text: chunk.into() }
        };
        stream_event(stream, turn_id, next, event)?;
        remaining = rest;
    }
    Ok(())
}

/// One serialized writer keeps provisional and main events in exact order.
struct ParallelStream {
    wire: UnixStream,
    next: Cell<u64>,
    turn_id: u64,
}

impl ParallelStream {
    fn event(&mut self, event: StreamEvent) -> io::Result<()> {
        stream_event(&mut self.wire, self.turn_id, &self.next, event)
    }

    fn chunks(&mut self, text: &str, final_text: bool) -> io::Result<()> {
        stream_chunks(&mut self.wire, self.turn_id, &self.next, text, final_text)
    }
}

fn stream_ask(
    stream: &mut UnixStream,
    config: &AgentConfig,
    turn_id: u64,
    prompt: &str,
    selection: crate::inference::TurnSelection<'_>,
    private: bool,
    provisional_enabled: bool,
) -> io::Result<()> {
    let writer = Arc::new(Mutex::new(ParallelStream {
        wire: stream.try_clone()?,
        next: Cell::new(0),
        turn_id,
    }));
    let closed = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let first_answer = Cell::new(false);
    // Start the optional worker without awaiting capability discovery or its
    // response. The admitted main Ask immediately takes the normal path below.
    if provisional_enabled {
        let config = config.clone();
        let prompt = prompt.to_owned();
        let writer = Arc::clone(&writer);
        let closed = Arc::clone(&closed);
        let _ = thread::Builder::new()
            .name("mentor-provisional".into())
            .spawn(move || {
                let scope = config
                    .brains
                    .status()
                    .ok()
                    .map(|(id, _, epoch, _)| (id, epoch));
                // Do not consume a slot while an earlier background request
                // still owns the model. The main turn takes this lane first.
                while !closed.load(Ordering::Acquire)
                    && started.elapsed() < crate::inference::provisional::DEADLINE
                    && !(crate::inference::turn_status(turn_id)
                        == crate::protocol::TurnState::Active
                        && config.reasoning.status().is_ok_and(|status| {
                            status.lane == crate::inference::coordinator::LaneState::Interactive
                        }))
                {
                    thread::sleep(Duration::from_millis(5));
                }
                let result = if closed.load(Ordering::Acquire) {
                    return;
                } else {
                    crate::inference::provisional::generate(&config, &prompt, started)
                };
                if closed.load(Ordering::Acquire)
                    || crate::inference::turn_status(turn_id) != crate::protocol::TurnState::Active
                {
                    return;
                }
                let Ok((brain, epoch)) =
                    config.brains.status().map(|(id, _, epoch, _)| (id, epoch))
                else {
                    return;
                };
                if scope.as_ref() != Some(&(brain, epoch)) {
                    return;
                }
                let Ok(mut writer) = writer.lock() else {
                    return;
                };
                if closed.load(Ordering::Acquire)
                    || crate::inference::turn_status(turn_id) != crate::protocol::TurnState::Active
                {
                    return;
                }
                let event = match result {
                    Ok(text) => {
                        tracing::debug!(
                            turn_id,
                            elapsed_ms = started.elapsed().as_millis(),
                            "First provisional text"
                        );
                        StreamEvent::Provisional { text }
                    }
                    Err(_) => StreamEvent::ProvisionalUnavailable,
                };
                let _ = writer.event(event);
            });
    }
    let wire = RefCell::new(stream);
    let mut confirm = |summary: &str| {
        closed.store(true, Ordering::Release);
        // Approval and event frames share the socket; keep each frame atomic.
        let _writer = writer
            .lock()
            .map_err(|_| io::Error::other("Stream writer poisoned"))?;
        approval(&mut wire.borrow_mut(), summary)
    };
    let mut on_answer = |text: &str| {
        closed.store(true, Ordering::Release);
        if !first_answer.replace(true) {
            tracing::debug!(
                turn_id,
                elapsed_ms = started.elapsed().as_millis(),
                "First classified answer delta"
            );
        }
        writer
            .lock()
            .map_err(|_| io::Error::other("Stream writer poisoned"))?
            .chunks(text, false)
    };
    let mut on_activity = |activity: TurnActivity| {
        writer
            .lock()
            .map_err(|_| io::Error::other("Stream writer poisoned"))?
            .event(StreamEvent::Activity { activity })
    };
    let result = if private {
        crate::inference::ask_private_stream_with_activity(
            config,
            turn_id,
            prompt,
            selection.read_path,
            selection.write_path,
            &mut confirm,
            &mut on_answer,
            &mut on_activity,
        )
    } else {
        crate::inference::ask_selected_stream_context_with_activity(
            config,
            turn_id,
            prompt,
            selection,
            &mut confirm,
            &mut on_answer,
            &mut on_activity,
        )
    };
    closed.store(true, Ordering::Release);
    tracing::debug!(
        turn_id,
        elapsed_ms = started.elapsed().as_millis(),
        "Streaming agent turn settled"
    );
    let mut writer = writer
        .lock()
        .map_err(|_| io::Error::other("Stream writer poisoned"))?;
    match result {
        Ok(reply) => {
            match crate::inference::deliver_ask_if_current(config, reply.authority_epoch, || {
                if let Some(grant) = &config.terminal_grant {
                    return grant.with_current(&config.brains, || {
                        writer.chunks(&reply.text, true)?;
                        writer.event(StreamEvent::Complete)
                    });
                }
                writer.chunks(&reply.text, true)?;
                writer.event(StreamEvent::Complete)
            }) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                    writer.event(StreamEvent::Error {
                        message: format!("Agent request cancelled: {error}"),
                    })
                }
                result => result,
            }
        }
        Err(error) => writer.event(StreamEvent::Error {
            message: format!("Agent request failed: {error}"),
        }),
    }
}

/// Apply one-session full-display permission without changing the selected
/// project or its separate read grant. A daemon restart always returns to off.
fn set_screen_monitor(
    config: &AgentConfig,
    enabled: bool,
) -> io::Result<crate::protocol::ObservationStatus> {
    let current = config.screen_monitor_enabled.load(Ordering::Acquire);
    let identity = if enabled && !current {
        Some(config.screen_source.identify(0, &[])?)
    } else {
        None
    };
    let mut policy = config
        .observation
        .lock()
        .map_err(|_| io::Error::other("Observation state unavailable"))?;
    if let Some(identity) = identity {
        // A project always has its own persistent store. General with memory
        // disabled still receives no writes through its scoped config.
        policy.enable_screen_monitor(identity, true)?;
    } else if !enabled && current {
        let epoch = policy.status()?.epoch;
        policy.change(epoch, ObservationAction::Revoke)?;
    }
    config
        .screen_monitor_enabled
        .store(enabled, Ordering::Release);
    policy.status()
}

/// A checked Screen monitor setting is the display capture permission. Legacy
/// window requests retain their per-turn approval. Stage events contain no pixels.
fn stream_grounded(
    stream: &mut UnixStream,
    config: &AgentConfig,
    turn_id: u64,
    prompt: &str,
    scope: Option<crate::protocol::ObservationScope>,
    expected_epoch: u64,
    foreground_window: u32,
) -> io::Result<()> {
    let next = Cell::new(0_u64);
    let peer = peer_pid(stream)?;
    same_executable_peer(peer)?;
    crate::screen_capture::foreground_window_visible(foreground_window, peer)?;
    let scope_text = scope
        .as_ref()
        .map_or("none".to_owned(), |scope| format!("{scope:?}"));
    let settings_enabled = config.screen_monitor_enabled.load(Ordering::Acquire)
        && matches!(scope.as_ref(), Some(crate::protocol::ObservationScope::Display { name }) if name == "all");
    if !settings_enabled
        && !approval(
            stream,
            &format!(
                "Capture {scope_text} once for this question; the question and answer remain transient"
            ),
        )?
    {
        return stream_event(
            stream,
            turn_id,
            &next,
            StreamEvent::Error {
                message: "Screen request was not approved; screen not examined".into(),
            },
        );
    }
    let wire = RefCell::new(stream);
    let mut on_stage = |phase| {
        crate::screen_capture::foreground_window_visible(foreground_window, peer)?;
        let id = random_id()?;
        stream_event(
            &mut wire.borrow_mut(),
            turn_id,
            &next,
            StreamEvent::Observation {
                phase,
                ack_id: id.clone(),
            },
        )?;
        let stream = wire.borrow_mut();
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        let decision = read_frame(&stream);
        stream.set_read_timeout(Some(Duration::from_secs(1)))?;
        let line = decision?;
        let ack: Decision = serde_json::from_slice(&line).map_err(io::Error::other)?;
        if !line.ends_with(b"\n") || ack.id != id || !ack.approve {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Foreground status was not acknowledged",
            ));
        }
        crate::screen_capture::foreground_window_visible(foreground_window, peer)
    };
    let result = crate::inference::grounded_ask_with_provenance(
        config,
        turn_id,
        prompt,
        scope.as_ref(),
        expected_epoch,
        &mut on_stage,
    );
    match result {
        Ok(answer) => finish_grounded_answer(
            &mut wire.borrow_mut(),
            config,
            turn_id,
            &next,
            answer,
            scope.as_ref(),
            || {
                crate::screen_capture::foreground_window_visible(foreground_window, peer)?;
                let selected = scope.as_ref().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::PermissionDenied, "Screen scope missing")
                })?;
                let lease = config
                    .observation
                    .lock()
                    .map_err(|_| io::Error::other("Observation state unavailable"))?
                    .lease(selected)?;
                // Native identity lookup runs after the policy lock is gone;
                // the delivery fence then rechecks the grant and epoch.
                let identity =
                    if matches!(selected, crate::protocol::ObservationScope::Display { .. }) {
                        config.screen_source.identify(0, &[])?
                    } else {
                        config
                            .screen_source
                            .identify(foreground_window, &lease.excluded_apps)?
                    };
                if identity != lease.identity {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "Selected window identity changed before delivery",
                    ));
                }
                Ok(())
            },
        ),
        Err(error) => stream_event(
            &mut wire.borrow_mut(),
            turn_id,
            &next,
            StreamEvent::Error {
                message: format!(
                    "Screen request failed; no grounded answer accepted. An image may already have been sent: {error}"
                ),
            },
        ),
    }
}

/// Deliver a buffered image answer only while the same authority is current.
/// The fence is shared with consent and owner mutations, so none can finish
/// between this final check and the first answer bytes. Visibility is sampled
/// immediately before the fence without holding a mutex over the X11 query.
fn finish_grounded_answer(
    stream: &mut UnixStream,
    config: &AgentConfig,
    turn_id: u64,
    next: &Cell<u64>,
    answer: crate::inference::GroundedAnswer,
    scope: Option<&crate::protocol::ObservationScope>,
    visible: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    if answer.captured
        && let Err(error) = visible()
    {
        return stream_event(
            stream,
            turn_id,
            next,
            StreamEvent::Error {
                message: format!("Screen answer unavailable: {error}"),
            },
        );
    }
    let emission = answer
        .captured
        .then(|| {
            config
                .emission_fence
                .lock()
                .map_err(|_| io::Error::other("Answer emission state poisoned"))
        })
        .transpose()?;
    let current = (|| {
        if !answer.captured {
            return Ok(());
        }
        let selected = scope.ok_or_else(|| {
            io::Error::new(io::ErrorKind::PermissionDenied, "Selected window missing")
        })?;
        let mut policy = config
            .observation
            .lock()
            .map_err(|_| io::Error::other("Observation state unavailable"))?;
        if answer.policy_epoch != Some(policy.status()?.epoch) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Screen grant changed before delivery",
            ));
        }
        let capture = policy.lease(selected)?;
        let storage = if answer.screen_derived {
            Some(policy.storage_lease(config.memory_enabled, false)?)
        } else {
            None
        };
        let engine = config
            .engine
            .lock()
            .map_err(|_| io::Error::other("Context engine lock poisoned"))?;
        if answer.authority_epoch != Some(engine.authority_epoch()) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Context changed before screen answer delivery",
            ));
        }
        for (id, revision) in &answer.selected_derived {
            let Some(storage) = storage.as_ref() else {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Screen evidence has no storage grant",
                ));
            };
            if engine
                .eligible_derived(*id, *revision, Some((&capture, storage)))?
                .is_none()
            {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Screen evidence changed before delivery",
                ));
            }
        }
        Ok(())
    })();
    if let Err(error) = current {
        drop(emission);
        return stream_event(
            stream,
            turn_id,
            next,
            StreamEvent::Error {
                message: format!("Screen answer unavailable: {error}"),
            },
        );
    }
    stream_chunks(stream, turn_id, next, &answer.text, true)?;
    stream_event(stream, turn_id, next, StreamEvent::Complete)
}

// Client-side function, called by our CLI
pub fn request_with_approval(
    command: &Request,
    on_approval: &mut dyn FnMut(&str, &str) -> io::Result<bool>,
) -> io::Result<Response> {
    request_at_with_approval(command, &socket_path()?, on_approval)
}

/// Temporary Mentor events are delivered separately from answer deltas.
pub fn request_stream_with_provisional(
    command: &Request,
    on_approval: &mut dyn FnMut(&str, &str) -> io::Result<bool>,
    on_delta: &mut dyn FnMut(&str) -> io::Result<()>,
    on_provisional: &mut dyn FnMut(Option<&str>) -> io::Result<()>,
    on_activity: &mut dyn FnMut(TurnActivity) -> io::Result<()>,
) -> io::Result<Response> {
    request_stream_at_with_events(
        command,
        &socket_path()?,
        on_approval,
        on_delta,
        &mut |_| Ok(()),
        on_provisional,
        on_activity,
        true,
    )
}

#[cfg(test)]
fn request_stream_at_with_approval(
    command: &Request,
    path: &Path,
    on_approval: &mut dyn FnMut(&str, &str) -> io::Result<bool>,
    on_delta: &mut dyn FnMut(&str) -> io::Result<()>,
) -> io::Result<Response> {
    request_stream_at_with_status(command, path, on_approval, on_delta, &mut |_| Ok(()))
}

#[cfg(test)]
fn request_stream_at_with_status(
    command: &Request,
    path: &Path,
    on_approval: &mut dyn FnMut(&str, &str) -> io::Result<bool>,
    on_delta: &mut dyn FnMut(&str) -> io::Result<()>,
    on_status: &mut dyn FnMut(crate::protocol::ObservationPhase) -> io::Result<()>,
) -> io::Result<Response> {
    request_stream_at_with_events(
        command,
        path,
        on_approval,
        on_delta,
        on_status,
        &mut |_| Ok(()),
        &mut |_| Ok(()),
        false,
    )
}

// This internal entrypoint keeps each event sink explicit so tests and the
// desktop can verify which ordered stream channel receives each frame.
#[allow(clippy::too_many_arguments)]
fn request_stream_at_with_events(
    command: &Request,
    path: &Path,
    on_approval: &mut dyn FnMut(&str, &str) -> io::Result<bool>,
    on_delta: &mut dyn FnMut(&str) -> io::Result<()>,
    on_status: &mut dyn FnMut(crate::protocol::ObservationPhase) -> io::Result<()>,
    on_provisional: &mut dyn FnMut(Option<&str>) -> io::Result<()>,
    on_activity: &mut dyn FnMut(TurnActivity) -> io::Result<()>,
    show_final_chunks: bool,
) -> io::Result<Response> {
    let turn_id = match command {
        Request::AskStream { turn_id, .. }
        | Request::PrivateAskStream { turn_id, .. }
        | Request::ScopedAskStream { turn_id, .. }
        | Request::GroundedAskStream { turn_id, .. } => turn_id,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected streaming Ask",
            ));
        }
    };
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(180)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let encoded = serde_json::to_vec(command).map_err(io::Error::other)?;
    if encoded.len() + 1 > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Request is too large",
        ));
    }
    stream.write_all(&encoded)?;
    stream.write_all(b"\n")?;
    let mut next = 0_u64;
    let mut final_text = String::new();
    let mut saw_delta = false;
    loop {
        let line = read_frame(&stream)?;
        if !line.ends_with(b"\n") || line.len() > MAX_FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Agent returned an incomplete or oversized stream event",
            ));
        }
        let response: Response = serde_json::from_slice(&line).map_err(io::Error::other)?;
        match response {
            Response::Approval { id, summary } => {
                let approve = on_approval(&id, &summary)?;
                let encoded =
                    serde_json::to_vec(&Decision { id, approve }).map_err(io::Error::other)?;
                stream.write_all(&encoded)?;
                stream.write_all(b"\n")?;
            }
            Response::Stream {
                turn_id: response_id,
                event_id,
                event,
            } => {
                if response_id != *turn_id || event_id != next + 1 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Stale or out-of-order stream event",
                    ));
                }
                next = event_id;
                match event {
                    StreamEvent::Provisional { text } => on_provisional(Some(&text))?,
                    StreamEvent::ProvisionalUnavailable => on_provisional(None)?,
                    StreamEvent::Activity { activity } => on_activity(activity)?,
                    StreamEvent::Delta { text } => {
                        saw_delta = true;
                        on_delta(&text)?;
                    }
                    StreamEvent::Observation { phase, ack_id } => {
                        on_status(phase)?;
                        let encoded = serde_json::to_vec(&Decision {
                            id: ack_id,
                            approve: true,
                        })
                        .map_err(io::Error::other)?;
                        stream.write_all(&encoded)?;
                        stream.write_all(b"\n")?;
                    }
                    StreamEvent::FinalChunk { text } => {
                        if final_text.len() + text.len() > 32_768 {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "Final stream answer exceeds limit",
                            ));
                        }
                        final_text.push_str(&text);
                        // The desktop can present classified final text after
                        // a tool-bearing round. Earlier live deltas already
                        // displayed that prefix, so never duplicate them.
                        if show_final_chunks && !saw_delta {
                            on_delta(&text)?;
                            std::thread::sleep(Duration::from_millis(40));
                        }
                    }
                    StreamEvent::Complete => return Ok(Response::Message { text: final_text }),
                    StreamEvent::Error { message } => return Ok(Response::Error { message }),
                }
            }
            Response::Error { message } if next == 0 => return Ok(Response::Error { message }),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Unexpected stream response",
                ));
            }
        }
    }
}

#[cfg(test)]
fn request_at(command: &Request, path: &Path) -> io::Result<Response> {
    request_at_with_approval(command, path, &mut |_, _| Ok(false))
}

fn request_at_with_approval(
    command: &Request,
    path: &Path,
    on_approval: &mut dyn FnMut(&str, &str) -> io::Result<bool>,
) -> io::Result<Response> {
    let mut stream = UnixStream::connect(path)?;

    let timeout = match command {
        Request::Ask { .. }
        | Request::ScopedAsk { .. }
        | Request::AskWithFile { .. }
        | Request::AskWithSelection { .. }
        | Request::PrivateAsk { .. }
        | Request::MemoryCorrect { .. }
        | Request::MemoryDelete { .. }
        | Request::MemoryDeleteScoped { .. }
        | Request::MemoryDormantDelete { .. }
        | Request::MemoryClear
        | Request::MemoryDeleteAll { .. }
        | Request::MemoryReuse { .. }
        | Request::ProjectCreate { .. }
        | Request::ProjectCreateNew { .. }
        | Request::ProjectRelink { .. }
        | Request::ProjectUnregister { .. }
        | Request::ProjectDeleteBrain { .. }
        | Request::ChatSelect { .. }
        | Request::ChatDelete { .. }
        | Request::ChatRename { .. }
        | Request::ChatArchive { .. }
        | Request::ChatSavedMemory { .. }
        | Request::ChatClear { .. }
        | Request::TerminalChange { enable: true, .. } => Duration::from_secs(180),
        Request::ObservationChange {
            action: ObservationAction::Grant { .. },
            ..
        } => Duration::from_secs(180),
        _ => Duration::from_secs(5),
    };

    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    // Serialize our Rust enum into JSON.
    let encoded = serde_json::to_vec(command).map_err(io::Error::other)?;
    if encoded.len() + 1 > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Request is too large",
        ));
    }

    // Send JSON followed by a newline.
    stream.write_all(&encoded)?;
    stream.write_all(b"\n")?;

    // Read the server's JSON response.
    loop {
        let line = read_frame(&stream)?;
        if !line.ends_with(b"\n") || line.len() > MAX_FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Agent returned an incomplete or oversized response",
            ));
        }
        let response: Response = serde_json::from_slice(&line).map_err(io::Error::other)?;
        match response {
            Response::Approval { id, summary } => {
                let approve = on_approval(&id, &summary)?;
                let encoded =
                    serde_json::to_vec(&Decision { id, approve }).map_err(io::Error::other)?;
                stream.write_all(&encoded)?;
                stream.write_all(b"\n")?;
            }
            response => return Ok(response),
        }
    }
}

fn approval(stream: &mut UnixStream, summary: &str) -> io::Result<bool> {
    approval_for(stream, summary, Duration::from_secs(60))
}

fn approval_for(stream: &mut UnixStream, summary: &str, timeout: Duration) -> io::Result<bool> {
    let id = random_id()?;
    write_response(
        stream,
        &Response::Approval {
            id: id.clone(),
            summary: summary.to_owned(),
        },
    )?;
    stream.set_read_timeout(Some(timeout))?;
    let line = read_frame(stream)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    if !line.ends_with(b"\n") || line.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid approval decision",
        ));
    }
    let decision: Decision = serde_json::from_slice(&line).map_err(io::Error::other)?;
    if decision.id != id {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Approval token mismatch",
        ));
    }
    Ok(decision.approve)
}

fn random_id() -> io::Result<String> {
    let mut random = [0_u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    Ok(random.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn read_frame(stream: &UnixStream) -> io::Result<Vec<u8>> {
    let mut line = Vec::new();
    BufReader::with_capacity(1, stream)
        .take((MAX_FRAME_BYTES + 1) as u64)
        .read_until(b'\n', &mut line)?;
    Ok(line)
}

fn write_response(stream: &mut UnixStream, response: &Response) -> io::Result<()> {
    let encoded = serde_json::to_vec(response).map_err(io::Error::other)?;
    if encoded.len() + 1 > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Response is too large",
        ));
    }
    stream.write_all(&encoded)?;
    stream.write_all(b"\n")
}

fn format_uptime(total_seconds: u64) -> String {
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;

    let mut parts = Vec::new();

    if hours > 0 {
        parts.push(format!("{hours} hour{}", if hours == 1 { "" } else { "s" }));
    }

    if minutes > 0 {
        parts.push(format!(
            "{minutes} minute{}",
            if minutes == 1 { "" } else { "s" }
        ));
    }

    if seconds > 0 || parts.is_empty() {
        parts.push(format!(
            "{seconds} second{}",
            if seconds == 1 { "" } else { "s" }
        ));
    }

    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::{
        IpcServer, MAX_FRAME_BYTES, MAX_WORKERS, approval_for, format_uptime, read_frame,
        request_at, request_at_with_approval, request_stream_at_with_approval,
        request_stream_at_with_status, set_screen_monitor, stream_chunks, stream_event,
        write_response,
    };
    use crate::config::AgentConfig;
    use crate::context::context_budget::ContextBudget;
    use crate::context::engine::ContextEngine;
    use crate::projects::Registry;
    use crate::protocol::{
        ActivityTool, BrainId, Decision, ObservationPhase, Request, Response, SpeechKind,
        StreamEvent, ToolPhase, TurnActivity,
    };
    use std::cell::Cell;
    use std::fs;
    use std::io::{self, BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    fn mock_model_request(wire: &mut TcpStream) -> serde_json::Value {
        wire.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut reader = BufReader::new(wire.try_clone().unwrap());
        let mut line = String::new();
        let mut length = 0;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some((key, value)) = line.split_once(':')
                && key.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    fn mock_model_response(wire: &mut TcpStream, reply: serde_json::Value) {
        let reply = reply.to_string();
        write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
    }

    // One admitted project lease feeds both requests. The provider holds each
    // response independently so the fixture can prove actual overlap.
    fn parallel_mentor_fixture(
        final_first: bool,
        main_error: bool,
        cancel_before_provisional: bool,
    ) {
        use std::sync::mpsc;

        let temp = tempfile::tempdir().unwrap();
        let private = temp.path().join("private");
        fs::create_dir(&private).unwrap();
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(private.join("dope-agent"));
        let root = temp.path().join("workspace");
        fs::create_dir(&root).unwrap();
        let project = registry.create_existing("Lesson", &root).unwrap();
        fs::write(root.join("private-note.txt"), "UNSEEN_FILE_MARKER").unwrap();
        let other_root = temp.path().join("other-workspace");
        fs::create_dir(&other_root).unwrap();
        let other = registry.create_existing("Other", &other_root).unwrap();
        ContextEngine::open_existing_at(&registry.database_path(&other.id).unwrap())
            .unwrap()
            .commit_exchange("OTHER_PROJECT_MARKER", "other answer", false)
            .unwrap();
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        model.set_nonblocking(true).unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let main_release = Arc::new(AtomicBool::new(false));
        let provisional_release = Arc::new(AtomicBool::new(false));
        let (seen_tx, seen_rx) = mpsc::channel();
        let main_gate = Arc::clone(&main_release);
        let provisional_gate = Arc::clone(&provisional_release);
        let provider = thread::spawn(move || {
            let mut handlers = Vec::new();
            let until = Instant::now() + Duration::from_secs(5);
            while handlers.len() < 3 && Instant::now() < until {
                let (mut wire, _) = match model.accept() {
                    Ok(pair) => pair,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("Mock accept: {error}"),
                };
                let seen = seen_tx.clone();
                let main_gate = Arc::clone(&main_gate);
                let provisional_gate = Arc::clone(&provisional_gate);
                handlers.push(thread::spawn(move || {
                    wire.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                    let mut reader = BufReader::new(wire.try_clone().unwrap());
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let is_get = line.starts_with("GET ");
                    let mut length = 0;
                    loop {
                        line.clear();
                        reader.read_line(&mut line).unwrap();
                        if line == "\r\n" { break; }
                        if let Some((key, value)) = line.split_once(':')
                            && key.eq_ignore_ascii_case("content-length") {
                            length = value.trim().parse().unwrap();
                        }
                    }
                    if is_get {
                        // A slow capacity lookup must not hold the main POST.
                        thread::sleep(Duration::from_millis(600));
                        seen.send(("capacity", Instant::now(), serde_json::Value::Null)).unwrap();
                        let body = serde_json::json!({"models":[{"key":"test-model","loaded_instances":[
                            {"id":"test-model","config":{"parallel":2}}
                        ]}]}).to_string();
                        write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                        return;
                    }
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    let provisional = body["max_tokens"] == 80;
                    let kind = if provisional { "provisional" } else { "main" };
                    seen.send((kind, Instant::now(), body)).unwrap();
                    let gate = if provisional { provisional_gate } else { main_gate };
                    let until = Instant::now() + Duration::from_secs(5);
                    while !gate.load(Ordering::Acquire) && Instant::now() < until {
                        thread::sleep(Duration::from_millis(2));
                    }
                    assert!(gate.load(Ordering::Acquire), "Mock response was never released");
                    if provisional {
                        let body = serde_json::json!({"choices":[{"message":{"content":
                            "What part of this question would you explore first?"},"finish_reason":"stop"}]}).to_string();
                        write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                    } else if main_error {
                        write!(wire, "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                    } else {
                        let body = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Verified final.\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                        write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                    }
                }));
            }
            assert_eq!(
                handlers.len(),
                3,
                "Both model calls and capacity lookup must arrive"
            );
            for handler in handlers {
                handler.join().unwrap();
            }
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        config
            .engine
            .lock()
            .unwrap()
            .commit_exchange("GENERAL_BRAIN_MARKER", "general answer", false)
            .unwrap();
        let router = Arc::clone(&config.brains);
        router.select_project(&registry, &project.id).unwrap();
        let lease = router.admit().unwrap();
        config.engine = Arc::clone(&lease.engine);
        config
            .engine
            .lock()
            .unwrap()
            .commit_exchange("CURRENT_PROJECT_MARKER", "current answer", false)
            .unwrap();
        config.workspace_grant = lease.root_grant.clone();
        config.memory_enabled = true;
        let (mut server_wire, client_wire) = UnixStream::pair().unwrap();
        client_wire
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let turn_id = if cancel_before_provisional {
            86_003
        } else if final_first {
            86_002
        } else if main_error {
            86_004
        } else {
            86_001
        };
        let began = Instant::now();
        let ask = thread::spawn(move || {
            super::stream_ask(
                &mut server_wire,
                &config,
                turn_id,
                "How can I approach this borrowing question?",
                crate::inference::TurnSelection::default(),
                false,
                true,
            )
        });
        let mut bodies = Vec::new();
        for _ in 0..3 {
            bodies.push(seen_rx.recv_timeout(Duration::from_secs(5)).unwrap());
        }
        let main = bodies.iter().find(|(kind, _, _)| *kind == "main").unwrap();
        let capacity = bodies
            .iter()
            .find(|(kind, _, _)| *kind == "capacity")
            .unwrap();
        let provisional = bodies
            .iter()
            .find(|(kind, _, _)| *kind == "provisional")
            .unwrap();
        assert!(main.1 < capacity.1, "Main POST waited for capacity lookup");
        assert_eq!(provisional.2["messages"].as_array().unwrap().len(), 2);
        assert!(provisional.2.get("tools").is_none());
        assert!(
            provisional.2["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("learner-first mentor")
        );
        // The main project turn keeps scoped file tools available. The model
        // need not use them for this abstract question; the provisional path
        // remains tool-free and has no project history.
        let main_tools = main.2["tools"].as_array().unwrap();
        assert!(
            main_tools
                .iter()
                .any(|tool| tool["function"]["name"] == "workspace_read")
        );
        assert!(
            main_tools
                .iter()
                .any(|tool| tool["function"]["name"] == "workspace_list")
        );
        assert!(
            !main_tools
                .iter()
                .any(|tool| tool["function"]["name"] == "diagnostic")
        );
        assert!(
            main.2["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("learner-first mentor")
        );
        for marker in [
            "GENERAL_BRAIN_MARKER",
            "OTHER_PROJECT_MARKER",
            "UNSEEN_FILE_MARKER",
        ] {
            assert!(!main.2.to_string().contains(marker));
            assert!(!provisional.2.to_string().contains(marker));
        }
        assert!(!provisional.2.to_string().contains("CURRENT_PROJECT_MARKER"));
        let mut events = Vec::new();
        if cancel_before_provisional {
            assert_eq!(
                crate::inference::cancel_turn(turn_id),
                crate::protocol::TurnState::CancelRequested
            );
        }
        if final_first || cancel_before_provisional {
            main_release.store(true, Ordering::Release);
        } else {
            provisional_release.store(true, Ordering::Release);
        }
        let client_wire = client_wire;
        // Typed work may arrive before the provisional or final content.
        // Wait for the first content/terminal event before releasing main.
        let first = loop {
            let event: Response =
                serde_json::from_slice(&read_frame(&client_wire).unwrap()).unwrap();
            let is_activity = matches!(
                event,
                Response::Stream {
                    event: StreamEvent::Activity { .. },
                    ..
                }
            );
            events.push(event);
            if !is_activity {
                break events.last().unwrap();
            }
        };
        let first_event_ms = began.elapsed().as_millis();
        let mut complete = matches!(
            first,
            Response::Stream {
                event: StreamEvent::Complete | StreamEvent::Error { .. },
                ..
            }
        );
        if !final_first && !cancel_before_provisional {
            main_release.store(true, Ordering::Release);
        }
        while !complete {
            let event: Response =
                serde_json::from_slice(&read_frame(&client_wire).unwrap()).unwrap();
            complete = matches!(
                event,
                Response::Stream {
                    event: StreamEvent::Complete | StreamEvent::Error { .. },
                    ..
                }
            );
            events.push(event);
        }
        eprintln!(
            "mock mentor: final_first={final_first} main_error={main_error} cancelled={cancel_before_provisional} first_event_ms={first_event_ms} terminal_ms={}",
            began.elapsed().as_millis()
        );
        provisional_release.store(true, Ordering::Release);
        ask.join().unwrap().unwrap();
        provider.join().unwrap();
        client_wire
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        assert!(
            read_frame(&client_wire).unwrap().is_empty(),
            "Late provisional event escaped"
        );
        let provisional_events = events
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    Response::Stream {
                        event: StreamEvent::Provisional { .. },
                        ..
                    }
                )
            })
            .count();
        assert_eq!(
            provisional_events,
            usize::from(!final_first && !cancel_before_provisional)
        );
        if main_error || cancel_before_provisional {
            assert!(events.iter().any(|event| matches!(
                event,
                Response::Stream {
                    event: StreamEvent::Error { .. },
                    ..
                }
            )));
            assert!(!events.iter().any(|event| matches!(
                event,
                Response::Stream {
                    event: StreamEvent::FinalChunk { .. },
                    ..
                }
            )));
        } else {
            assert!(events.iter().any(|event| matches!(event,
                Response::Stream { event: StreamEvent::FinalChunk { text }, .. } if text == "Verified final.")));
        }
        let brain = lease.engine.lock().unwrap();
        let exchanges = brain.recent_exchanges().unwrap();
        assert_eq!(
            exchanges.len(),
            if main_error || cancel_before_provisional {
                1
            } else {
                2
            }
        );
        if !main_error && !cancel_before_provisional {
            assert_eq!(exchanges.last().unwrap().answer, "Verified final.");
        }
    }

    #[test]
    fn mentor_provisional_and_main_overlap_with_separate_context() {
        parallel_mentor_fixture(false, false, false);
    }

    #[test]
    fn mentor_final_first_discards_late_provisional() {
        parallel_mentor_fixture(true, false, false);
    }

    #[test]
    fn mentor_main_failure_never_commits_provisional_as_an_answer() {
        parallel_mentor_fixture(false, true, false);
    }

    #[test]
    fn mentor_cancel_discards_late_provisional_and_final() {
        parallel_mentor_fixture(false, false, true);
    }

    #[test]
    fn client_keeps_provisional_status_out_of_canonical_answer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("provisional.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let _: Request = serde_json::from_slice(&read_frame(&wire).unwrap()).unwrap();
            let next = Cell::new(0);
            stream_event(
                &mut wire,
                99,
                &next,
                StreamEvent::Provisional {
                    text: "What would you try?".into(),
                },
            )
            .unwrap();
            stream_event(
                &mut wire,
                99,
                &next,
                StreamEvent::FinalChunk {
                    text: "Verified answer.".into(),
                },
            )
            .unwrap();
            stream_event(&mut wire, 99, &next, StreamEvent::Complete).unwrap();
        });
        let mut temporary = Vec::new();
        let mut visible = Vec::new();
        let answer = super::request_stream_at_with_events(
            &Request::AskStream {
                turn_id: 99,
                prompt: "question".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
            },
            &path,
            &mut |_, _| Ok(false),
            &mut |text| {
                visible.push(text.to_owned());
                Ok(())
            },
            &mut |_| Ok(()),
            &mut |text| {
                temporary.push(text.map(str::to_owned));
                Ok(())
            },
            &mut |_| Ok(()),
            true,
        )
        .unwrap();
        assert_eq!(temporary, [Some("What would you try?".into())]);
        assert_eq!(visible, ["Verified answer."]);
        assert_eq!(
            answer,
            Response::Message {
                text: "Verified answer.".into()
            }
        );
        server.join().unwrap();
    }

    #[test]
    fn activity_frames_are_ordered_and_do_not_change_final_answer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("activity.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let _: Request = serde_json::from_slice(&read_frame(&wire).unwrap()).unwrap();
            let activity = Response::Stream {
                turn_id: 44,
                event_id: 1,
                event: StreamEvent::Activity {
                    activity: TurnActivity::Tool {
                        tool: ActivityTool::Read,
                        phase: ToolPhase::Proposed,
                    },
                },
            };
            let encoded = serde_json::to_vec(&activity).unwrap();
            let middle = encoded.len() / 2;
            wire.write_all(&encoded[..middle]).unwrap();
            wire.write_all(&encoded[middle..]).unwrap();
            wire.write_all(b"\n").unwrap();
            stream_event(
                &mut wire,
                44,
                &Cell::new(1),
                StreamEvent::FinalChunk {
                    text: "Final answer".into(),
                },
            )
            .unwrap();
            stream_event(&mut wire, 44, &Cell::new(2), StreamEvent::Complete).unwrap();
        });
        let mut activity = Vec::new();
        let answer = super::request_stream_at_with_events(
            &Request::AskStream {
                turn_id: 44,
                prompt: "question".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
            },
            &path,
            &mut |_, _| panic!("No approval expected"),
            &mut |_| Ok(()),
            &mut |_| Ok(()),
            &mut |_| Ok(()),
            &mut |item| {
                activity.push(item);
                Ok(())
            },
            false,
        )
        .unwrap();
        assert_eq!(
            activity,
            [TurnActivity::Tool {
                tool: ActivityTool::Read,
                phase: ToolPhase::Proposed
            }]
        );
        assert_eq!(
            answer,
            Response::Message {
                text: "Final answer".into()
            }
        );
        server.join().unwrap();
    }

    #[test]
    fn duplicate_activity_frame_is_rejected_before_display() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("duplicate-activity.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let _ = read_frame(&wire).unwrap();
            let event = StreamEvent::Activity {
                activity: TurnActivity::ModelRequest,
            };
            write_response(
                &mut wire,
                &Response::Stream {
                    turn_id: 45,
                    event_id: 1,
                    event,
                },
            )
            .unwrap();
            write_response(
                &mut wire,
                &Response::Stream {
                    turn_id: 45,
                    event_id: 1,
                    event: StreamEvent::Activity {
                        activity: TurnActivity::RejectedCall,
                    },
                },
            )
            .unwrap();
        });
        let mut shown = Vec::new();
        let error = super::request_stream_at_with_events(
            &Request::AskStream {
                turn_id: 45,
                prompt: "question".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
            },
            &path,
            &mut |_, _| Ok(false),
            &mut |_| Ok(()),
            &mut |_| Ok(()),
            &mut |_| Ok(()),
            &mut |item| {
                shown.push(item);
                Ok(())
            },
            false,
        )
        .unwrap_err();
        assert_eq!(shown, [TurnActivity::ModelRequest]);
        assert!(error.to_string().contains("out-of-order"));
        server.join().unwrap();
    }

    #[test]
    fn streamed_denied_write_reports_safe_activity_before_final_answer() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("never.md");
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            for round in 0..2 {
                let (mut wire, _) = model.accept().unwrap();
                let request = mock_model_request(&mut wire);
                assert_eq!(request["stream"], true);
                let (delta, reason) = if round == 0 {
                    (
                        serde_json::json!({"tool_calls":[{"index":0,"id":"write_once","type":"function","function":{"name":"write","arguments":"{\"content\":\"SECRET_PAYLOAD\"}"}}]}),
                        "tool_calls",
                    )
                } else {
                    (serde_json::json!({"content":"Provider final"}), "stop")
                };
                let event = serde_json::json!({"choices":[{"index":0,"delta":delta}]});
                let finish =
                    serde_json::json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}]});
                let body = format!("data: {event}\n\ndata: {finish}\n\ndata: [DONE]\n\n");
                write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        let server = RunningServer::with_config(Arc::new(config));
        let mut activities = Vec::new();
        let mut visible_answer = String::new();
        let mut approvals = 0;
        let answer = super::request_stream_at_with_events(
            &Request::AskStream {
                turn_id: 97_777,
                prompt: "Save a note".into(),
                read_path: None,
                write_path: Some(target.to_string_lossy().into_owned()),
                model: None,
                image_path: None,
            },
            &server.socket.path,
            &mut |_, _| {
                approvals += 1;
                Ok(false)
            },
            &mut |delta| {
                visible_answer.push_str(delta);
                Ok(())
            },
            &mut |_| Ok(()),
            &mut |_| Ok(()),
            &mut |item| {
                activities.push(item);
                Ok(())
            },
            true,
        )
        .unwrap();
        assert_eq!(approvals, 1);
        assert!(!target.exists());
        assert!(activities.contains(&TurnActivity::Tool {
            tool: ActivityTool::Write,
            phase: ToolPhase::Proposed
        }));
        assert!(activities.contains(&TurnActivity::Tool {
            tool: ActivityTool::Write,
            phase: ToolPhase::AwaitingApproval
        }));
        assert!(activities.contains(&TurnActivity::Tool {
            tool: ActivityTool::Write,
            phase: ToolPhase::NotApproved
        }));
        assert!(!activities.iter().any(|item| matches!(
            item,
            TurnActivity::Tool {
                tool: ActivityTool::Write,
                phase: ToolPhase::Started | ToolPhase::Succeeded | ToolPhase::Failed
            }
        )));
        let work = serde_json::to_string(&activities).unwrap();
        assert!(!work.contains("SECRET_PAYLOAD"));
        assert!(!work.contains(target.to_str().unwrap()));
        assert!(
            matches!(answer, Response::Message { text } if text.contains("not executed") || text.contains("User denied"))
        );
        assert!(!visible_answer.is_empty());
        provider.join().unwrap();
    }

    #[test]
    fn screen_stage_requires_client_status_callback_before_ack() {
        for visible in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("stage.sock");
            let listener = UnixListener::bind(&path).unwrap();
            let server = thread::spawn(move || {
                let (mut wire, _) = listener.accept().unwrap();
                let _: Request = serde_json::from_slice(&read_frame(&wire).unwrap()).unwrap();
                stream_event(
                    &mut wire,
                    41,
                    &Cell::new(0),
                    StreamEvent::Observation {
                        phase: ObservationPhase::Capturing,
                        ack_id: "stage-token".into(),
                    },
                )
                .unwrap();
                wire.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                let line = read_frame(&wire).unwrap();
                if visible {
                    let ack: Decision = serde_json::from_slice(&line).unwrap();
                    assert_eq!(ack.id, "stage-token");
                    assert!(ack.approve);
                } else {
                    assert!(line.is_empty());
                }
            });
            let request = Request::GroundedAskStream {
                turn_id: 41,
                prompt: "screen".into(),
                scope: None,
                expected_epoch: 0,
                foreground_window: 1,
            };
            let result = request_stream_at_with_status(
                &request,
                &path,
                &mut |_, _| Ok(false),
                &mut |_| Ok(()),
                &mut |_| {
                    if visible {
                        Ok(())
                    } else {
                        Err(std::io::Error::other("window hidden"))
                    }
                },
            );
            assert!(result.is_err()); // The fixture ends after the stage ACK.
            server.join().unwrap();
        }
    }

    #[test]
    fn stream_client_keeps_exact_ids_and_reassembles_long_final() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stream.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let request: Request = serde_json::from_slice(&read_frame(&wire).unwrap()).unwrap();
            assert!(matches!(request, Request::AskStream { turn_id: 77, .. }));
            let next = Cell::new(0);
            stream_chunks(&mut wire, 77, &next, "Early 🌿.", false).unwrap();
            stream_chunks(&mut wire, 77, &next, &"A".repeat(10_000), true).unwrap();
            stream_event(&mut wire, 77, &next, StreamEvent::Complete).unwrap();
        });
        let mut deltas = String::new();
        let result = request_stream_at_with_approval(
            &Request::AskStream {
                turn_id: 77,
                prompt: "test".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
            },
            &path,
            &mut |_, _| panic!("No approval expected"),
            &mut |delta| {
                deltas.push_str(delta);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(deltas, "Early 🌿.");
        assert_eq!(
            result,
            Response::Message {
                text: "A".repeat(10_000)
            }
        );
        server.join().unwrap();
    }

    #[test]
    fn stream_client_rejects_stale_event_and_preserves_approval() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stream.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let _ = read_frame(&wire).unwrap();
            write_response(
                &mut wire,
                &Response::Approval {
                    id: "exact".into(),
                    summary: "Confirm".into(),
                },
            )
            .unwrap();
            let decision: crate::protocol::Decision =
                serde_json::from_slice(&read_frame(&wire).unwrap()).unwrap();
            assert_eq!(decision.id, "exact");
            assert!(!decision.approve);
            write_response(
                &mut wire,
                &Response::Stream {
                    turn_id: 11,
                    event_id: 2,
                    event: StreamEvent::Complete,
                },
            )
            .unwrap();
        });
        let mut approvals = 0;
        let error = request_stream_at_with_approval(
            &Request::AskStream {
                turn_id: 11,
                prompt: "test".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
            },
            &path,
            &mut |_, summary| {
                approvals += 1;
                assert_eq!(summary, "Confirm");
                Ok(false)
            },
            &mut |_| Ok(()),
        )
        .unwrap_err();
        assert_eq!(approvals, 1);
        assert!(error.to_string().contains("out-of-order"));
        server.join().unwrap();
    }

    #[test]
    fn stream_disconnect_after_delta_is_not_a_completed_answer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stream-disconnect.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let _ = read_frame(&wire).unwrap();
            write_response(
                &mut wire,
                &Response::Stream {
                    turn_id: 78,
                    event_id: 1,
                    event: StreamEvent::Delta {
                        text: "Unfinished".into(),
                    },
                },
            )
            .unwrap();
        });
        let mut delta = String::new();
        let error = request_stream_at_with_approval(
            &Request::AskStream {
                turn_id: 78,
                prompt: "test".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
            },
            &path,
            &mut |_, _| panic!("No approval expected"),
            &mut |text| {
                delta.push_str(text);
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(delta, "Unfinished");
        assert!(matches!(
            error.kind(),
            std::io::ErrorKind::InvalidData | std::io::ErrorKind::UnexpectedEof
        ));
        server.join().unwrap();
    }

    struct TestSocket {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TestSocket {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "dope-agent-test-{}-{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
            let path = dir.join("agent.sock");
            Self { dir, path }
        }
    }

    impl Drop for TestSocket {
        fn drop(&mut self) {
            if self.path.exists() {
                fs::remove_file(&self.path).unwrap();
            }
            fs::remove_file(self.path.with_extension("lock")).unwrap();
            fs::remove_dir(&self.dir).unwrap();
        }
    }

    struct RunningServer {
        socket: TestSocket,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl RunningServer {
        fn new() -> Self {
            Self::with_config(test_config())
        }

        fn with_config(config: Arc<AgentConfig>) -> Self {
            // Fixtures sometimes replace the transient engine after building
            // AgentConfig; keep the test router on that exact store.
            config
                .brains
                .set_general(Arc::clone(&config.engine))
                .unwrap();
            let socket = TestSocket::new();
            let mut server = IpcServer::bind_at(socket.path.clone(), config).unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&stop);
            let thread = thread::spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    server.poll(Instant::now()).unwrap();
                    thread::sleep(Duration::from_millis(2));
                }
            });
            Self {
                socket,
                stop,
                thread: Some(thread),
            }
        }

        fn request(&self, request: &Request) -> Response {
            request_at(request, &self.socket.path).unwrap()
        }
    }

    impl Drop for RunningServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            self.thread.take().unwrap().join().unwrap();
        }
    }

    #[test]
    fn export_preview_chunk_fits_the_owner_ipc_frame_after_json_escaping() {
        let source = "\0".repeat(2048);
        let chunk = super::export_chunk(&source, 0).unwrap();
        assert!(serde_json::to_vec(&chunk).unwrap().len() < MAX_FRAME_BYTES);
    }

    #[test]
    fn chat_export_preview_matches_atomic_save_and_rejects_stale_sources() {
        let config = test_config();
        let engine = Arc::clone(&config.engine);
        let server = RunningServer::with_config(config);
        let (brain_epoch, chat_id, chat_epoch) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch,
                chat,
                chat_epoch,
                ..
            } => (brain_epoch, chat.id, chat_epoch),
            other => panic!("{other:?}"),
        };
        engine
            .lock()
            .unwrap()
            .commit_exchange("Café 🌿\n## Assistant", "Answer", false)
            .unwrap();
        let ticket = match server.request(&Request::ChatExportPreview {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: chat_id.clone(),
            expected_chat_epoch: chat_epoch,
            turns: Vec::new(),
            include_tool_backed: false,
        }) {
            Response::ChatExportPrepared { ticket } => ticket,
            other => panic!("{other:?}"),
        };
        let mut preview = String::new();
        let mut offset = 0;
        loop {
            match server.request(&Request::ChatExportRead {
                ticket: ticket.clone(),
                offset,
            }) {
                Response::ChatExportChunk {
                    offset: returned,
                    text,
                    next_offset,
                } => {
                    assert_eq!(returned, offset);
                    preview.push_str(&text);
                    match next_offset {
                        Some(next) => offset = next,
                        None => break,
                    }
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(preview.len(), ticket.bytes);
        assert!(preview.contains("## User\n> Café 🌿\n> ## Assistant\n## Assistant\n> Answer"));
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("chat.md");
        match server.request(&Request::ChatExportSave {
            ticket: ticket.clone(),
            path: file.to_str().unwrap().into(),
        }) {
            Response::ChatExportSaved { bytes, sha256, .. } => {
                assert_eq!(bytes, ticket.bytes);
                assert_eq!(sha256, ticket.sha256);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), preview);
        // A manual adapter check can retain these exact IPC-saved fixture
        // bytes outside the temporary test directory when requested.
        if let Some(path) = std::env::var_os("DOPE_EXPORT_FIXTURE_PATH") {
            fs::copy(&file, path).unwrap();
        }
        assert!(matches!(
            server.request(&Request::ChatExportSave {
                ticket: ticket.clone(),
                path: file.to_str().unwrap().into(),
            }),
            Response::Error { .. }
        ));
        let changed = directory.path().join("changed.md");
        engine
            .lock()
            .unwrap()
            .commit_exchange("Later", "Second", false)
            .unwrap();
        assert!(matches!(
            server.request(&Request::ChatExportRead {
                ticket: ticket.clone(),
                offset: 0,
            }),
            Response::Error { .. }
        ));
        assert!(matches!(
            server.request(&Request::ChatExportSave {
                ticket,
                path: changed.to_str().unwrap().into(),
            }),
            Response::Error { .. }
        ));
        assert!(!changed.exists());
        let fresh = match server.request(&Request::ChatExportPreview {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: chat_id.clone(),
            expected_chat_epoch: chat_epoch,
            turns: Vec::new(),
            include_tool_backed: false,
        }) {
            Response::ChatExportPrepared { ticket } => ticket,
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&Request::ChatDelete {
                brain: BrainId::General,
                epoch: brain_epoch,
                chat_id: chat_id.clone(),
                expected_chat_epoch: chat_epoch,
                confirm_id: chat_id,
            }),
            Response::ChatStatus { .. }
        ));
        assert!(matches!(
            server.request(&Request::ChatExportSave {
                ticket: fresh,
                path: changed.to_str().unwrap().into(),
            }),
            Response::Error { .. }
        ));
        assert!(!changed.exists());
        assert_eq!(fs::read_to_string(file).unwrap(), preview);
    }

    #[test]
    fn keyed_text_and_final_voice_text_replay_only_the_committed_chat() {
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            for streamed in [false, true] {
                let (mut wire, _) = model.accept().unwrap();
                let request = mock_model_request(&mut wire);
                let prompt = if streamed {
                    "finalized voice words"
                } else {
                    "first text turn"
                };
                assert!(request.to_string().contains(prompt));
                if streamed {
                    let body = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"voice answer\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                    write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                } else {
                    mock_model_response(
                        &mut wire,
                        serde_json::json!({"choices":[{"message":{"content":"text answer"}}]}),
                    );
                }
            }
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        let engine = Arc::clone(&config.engine);
        let server = RunningServer::with_config(Arc::new(config));
        let (brain_epoch, first_chat, first_chat_epoch) = match server.request(&Request::ChatStatus)
        {
            Response::ChatStatus {
                brain: BrainId::General,
                brain_epoch,
                chat,
                chat_epoch,
                ..
            } => (brain_epoch, chat.id, chat_epoch),
            other => panic!("{other:?}"),
        };
        let second_chat = match server.request(&Request::ChatCreate {
            brain: BrainId::General,
            epoch: brain_epoch,
            title: "Second".into(),
        }) {
            Response::ChatCreated { chat, .. } => chat.id,
            other => panic!("{other:?}"),
        };
        let second_epoch = match server.request(&Request::ChatSelect {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: second_chat.clone(),
            expected_chat_epoch: first_chat_epoch,
        }) {
            Response::ChatStatus {
                chat, chat_epoch, ..
            } if chat.id == second_chat => chat_epoch,
            other => panic!("{other:?}"),
        };
        let old_scope = Request::ScopedAsk {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat: Some(crate::protocol::ChatRef {
                id: first_chat.clone(),
                epoch: first_chat_epoch,
            }),
            turn_key: None,
            references: Vec::new(),
            prompt: "stale client".into(),
            read_path: None,
            write_path: None,
            model: None,
            image_path: None,
            private: false,
        };
        assert!(matches!(server.request(&old_scope), Response::Error { .. }));
        let text_key = "a".repeat(32);
        let text = Request::ScopedAsk {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat: Some(crate::protocol::ChatRef {
                id: second_chat.clone(),
                epoch: second_epoch,
            }),
            turn_key: Some(text_key.clone()),
            references: Vec::new(),
            prompt: "first text turn".into(),
            read_path: None,
            write_path: None,
            model: None,
            image_path: None,
            private: false,
        };
        assert!(
            matches!(server.request(&text), Response::Message { text } if text == "text answer")
        );
        assert!(
            matches!(server.request(&text), Response::Message { text } if text == "text answer")
        );
        let wrong_prompt = Request::ScopedAsk {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat: Some(crate::protocol::ChatRef {
                id: second_chat.clone(),
                epoch: second_epoch,
            }),
            turn_key: Some(text_key.clone()),
            references: Vec::new(),
            prompt: "different text".into(),
            read_path: None,
            write_path: None,
            model: None,
            image_path: None,
            private: false,
        };
        assert!(matches!(
            server.request(&wrong_prompt),
            Response::Error { .. }
        ));
        let voice_key = "b".repeat(32);
        let voice = Request::ScopedAskStream {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat: Some(crate::protocol::ChatRef {
                id: second_chat.clone(),
                epoch: second_epoch,
            }),
            turn_key: Some(voice_key.clone()),
            references: Vec::new(),
            turn_id: 99_201,
            prompt: "finalized voice words".into(),
            read_path: None,
            write_path: None,
            model: None,
            image_path: None,
            private: false,
        };
        for _ in 0..2 {
            let result = request_stream_at_with_approval(
                &voice,
                &server.socket.path,
                &mut |_, _| panic!("No action expected"),
                &mut |_| Ok(()),
            )
            .unwrap();
            assert!(
                matches!(&result, Response::Message { text } if text == "voice answer"),
                "{result:?}"
            );
        }
        provider.join().unwrap();
        let guard = engine.lock().unwrap();
        for (key, expected_request) in [
            (text_key, "first text turn"),
            (voice_key, "finalized voice words"),
        ] {
            let (chat_id, exchange) = guard.committed_turn(&key).unwrap().unwrap();
            assert_eq!(chat_id, second_chat);
            assert_eq!(exchange.request, expected_request);
        }
        assert_eq!(guard.list_chats().unwrap().len(), 2);
    }

    #[test]
    fn provider_inputs_obey_chat_history_memory_choice_and_one_request_reference() {
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            let mut bodies = Vec::new();
            for round in 0..7 {
                let (mut wire, _) = model.accept().unwrap();
                bodies.push(mock_model_request(&mut wire).to_string());
                if round == 5 {
                    let body = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"fixture stream answer\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                    write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                } else {
                    mock_model_response(
                        &mut wire,
                        serde_json::json!({
                            "choices":[{"message":{"content":"fixture answer"}}]
                        }),
                    );
                }
            }
            bodies
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        let engine = Arc::clone(&config.engine);
        let server = RunningServer::with_config(Arc::new(config));
        let (brain_epoch, first, first_epoch) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch,
                chat,
                chat_epoch,
                ..
            } => (brain_epoch, chat.id, chat_epoch),
            other => panic!("{other:?}"),
        };
        let ask =
            |chat_id: &str,
             chat_epoch: i64,
             key: char,
             prompt: &str,
             references: Vec<crate::protocol::ChatTurnRef>| Request::ScopedAsk {
                brain: BrainId::General,
                epoch: brain_epoch,
                chat: Some(crate::protocol::ChatRef {
                    id: chat_id.into(),
                    epoch: chat_epoch,
                }),
                turn_key: Some(key.to_string().repeat(32)),
                references,
                prompt: prompt.into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
                private: false,
            };
        assert!(matches!(
            server.request(&ask(
                &first,
                first_epoch,
                '1',
                "lunarbridge old question",
                Vec::new()
            )),
            Response::Message { .. }
        ));
        let first_turn = engine
            .lock()
            .unwrap()
            .committed_turn(&"1".repeat(32))
            .unwrap()
            .unwrap()
            .1
            .id;
        {
            let mut guard = engine.lock().unwrap();
            let source = guard
                .commit_exchange("lunarbridge source", "old", false)
                .unwrap();
            guard
                .correct(source, 1, "lunarbridge CORRECTION_MARKER")
                .unwrap();
        }
        let second = match server.request(&Request::ChatCreate {
            brain: BrainId::General,
            epoch: brain_epoch,
            title: "Second".into(),
        }) {
            Response::ChatCreated { chat, .. } => chat.id,
            other => panic!("{other:?}"),
        };
        let second_epoch = match server.request(&Request::ChatSelect {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: second.clone(),
            expected_chat_epoch: first_epoch,
        }) {
            Response::ChatStatus { chat_epoch, .. } => chat_epoch,
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&ask(
                &second,
                second_epoch,
                '2',
                "lunarbridge current",
                Vec::new()
            )),
            Response::Message { .. }
        ));
        let off_epoch = engine
            .lock()
            .unwrap()
            .set_active_saved_memory(second_epoch, false)
            .unwrap();
        assert!(matches!(
            server.request(&ask(
                &second,
                off_epoch,
                '3',
                "lunarbridge without memory",
                Vec::new()
            )),
            Response::Message { .. }
        ));
        let reference = crate::protocol::ChatTurnRef {
            chat_id: first.clone(),
            exchange_id: first_turn,
            revision: 1,
        };
        assert!(matches!(
            server.request(&ask(
                &second,
                off_epoch,
                '4',
                "lunarbridge with reference",
                vec![reference.clone()]
            )),
            Response::Message { .. }
        ));
        assert!(matches!(
            server.request(&ask(
                &second,
                off_epoch,
                '5',
                "lunarbridge afterward",
                Vec::new()
            )),
            Response::Message { .. }
        ));
        assert!(matches!(
            server.request(&Request::ScopedAsk {
                brain: BrainId::General,
                epoch: brain_epoch,
                chat: Some(crate::protocol::ChatRef {
                    id: second.clone(),
                    epoch: off_epoch
                }),
                turn_key: None,
                references: vec![reference.clone()],
                prompt: "private reference forbidden".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
                private: true,
            }),
            Response::Error { .. }
        ));
        let streamed = Request::ScopedAskStream {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat: Some(crate::protocol::ChatRef {
                id: second.clone(),
                epoch: off_epoch,
            }),
            turn_key: Some("7".repeat(32)),
            references: Vec::new(),
            turn_id: 99_204,
            prompt: "lunarbridge voice finalized".into(),
            read_path: None,
            write_path: None,
            model: None,
            image_path: None,
            private: false,
        };
        assert!(matches!(request_stream_at_with_approval(
            &streamed, &server.socket.path, &mut |_, _| panic!("No action expected"),
            &mut |_| Ok(()),
        ).unwrap(), Response::Message { text } if text == "fixture stream answer"));
        let return_epoch = match server.request(&Request::ChatSelect {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: first.clone(),
            expected_chat_epoch: off_epoch,
        }) {
            Response::ChatStatus { chat_epoch, .. } => chat_epoch,
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&ask(
                &first,
                return_epoch,
                '6',
                "lunarbridge return",
                Vec::new()
            )),
            Response::Message { .. }
        ));
        let bodies = provider.join().unwrap();
        assert!(bodies[1].contains("CORRECTION_MARKER"));
        assert!(!bodies[1].contains("lunarbridge old question"));
        assert!(!bodies[1].contains("lunarbridge source"));
        assert!(!bodies[2].contains("CORRECTION_MARKER"));
        assert!(!bodies[2].contains("lunarbridge old question"));
        assert!(bodies[2].contains("lunarbridge current"));
        assert!(bodies[3].contains("lunarbridge old question"));
        assert!(!bodies[3].contains("CORRECTION_MARKER"));
        assert!(!bodies[4].contains("lunarbridge old question"));
        assert!(!bodies[4].contains("CORRECTION_MARKER"));
        assert!(!bodies[5].contains("lunarbridge old question"));
        assert!(!bodies[5].contains("CORRECTION_MARKER"));
        assert!(bodies[6].contains("lunarbridge old question"));
        assert!(!bodies[6].contains("lunarbridge current"));
        engine.lock().unwrap().forget(first_turn).unwrap();
        let final_epoch = match server.request(&Request::ChatSelect {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: second.clone(),
            expected_chat_epoch: return_epoch,
        }) {
            Response::ChatStatus { chat_epoch, .. } => chat_epoch,
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&ask(
                &second,
                final_epoch,
                '8',
                "deleted reference forbidden",
                vec![reference]
            )),
            Response::Error { .. }
        ));
    }

    #[test]
    fn chat_switch_waits_for_stream_delivery_while_ping_stays_responsive() {
        use std::sync::mpsc;

        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let (provider_ready, ready) = mpsc::channel();
        let (release, provider_release) = mpsc::channel();
        let provider = thread::spawn(move || {
            let (mut wire, _) = model.accept().unwrap();
            let request = mock_model_request(&mut wire);
            assert!(request.to_string().contains("still streaming"));
            provider_ready.send(()).unwrap();
            provider_release
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            let body = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"old chat answer\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
            write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        let engine = Arc::clone(&config.engine);
        let server = RunningServer::with_config(Arc::new(config));
        let (brain_epoch, old_chat, old_epoch) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch,
                chat,
                chat_epoch,
                ..
            } => (brain_epoch, chat.id, chat_epoch),
            other => panic!("{other:?}"),
        };
        let next_chat = match server.request(&Request::ChatCreate {
            brain: BrainId::General,
            epoch: brain_epoch,
            title: "After stream".into(),
        }) {
            Response::ChatCreated { chat, .. } => chat.id,
            other => panic!("{other:?}"),
        };
        let socket = server.socket.path.clone();
        let old_chat_ref = crate::protocol::ChatRef {
            id: old_chat.clone(),
            epoch: old_epoch,
        };
        let ask = thread::spawn(move || {
            request_stream_at_with_approval(
                &Request::ScopedAskStream {
                    brain: BrainId::General,
                    epoch: brain_epoch,
                    chat: Some(old_chat_ref),
                    turn_key: Some("c".repeat(32)),
                    references: Vec::new(),
                    turn_id: 99_202,
                    prompt: "still streaming".into(),
                    read_path: None,
                    write_path: None,
                    model: None,
                    image_path: None,
                    private: false,
                },
                &socket,
                &mut |_, _| panic!("No action expected"),
                &mut |_| Ok(()),
            )
        });
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        let socket = server.socket.path.clone();
        let next_chat_for_switch = next_chat.clone();
        let (switched, switch_result) = mpsc::channel();
        let switch = thread::spawn(move || {
            let response = request_at(
                &Request::ChatSelect {
                    brain: BrainId::General,
                    epoch: brain_epoch,
                    chat_id: next_chat_for_switch,
                    expected_chat_epoch: old_epoch,
                },
                &socket,
            )
            .unwrap();
            switched.send(response).unwrap();
        });
        assert_eq!(server.request(&Request::Ping), Response::Pong);
        assert!(
            switch_result
                .recv_timeout(Duration::from_millis(100))
                .is_err()
        );
        release.send(()).unwrap();
        assert!(
            matches!(ask.join().unwrap().unwrap(), Response::Message { text } if text == "old chat answer")
        );
        let selection = switch_result.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(selection, Response::ChatStatus { chat, .. } if chat.id == next_chat));
        switch.join().unwrap();
        provider.join().unwrap();
        let (chat_id, exchange) = engine
            .lock()
            .unwrap()
            .committed_turn(&"c".repeat(32))
            .unwrap()
            .unwrap();
        assert_eq!(chat_id, old_chat);
        assert_eq!(exchange.answer, "old chat answer");
    }

    #[test]
    fn cancelled_stream_cannot_commit_into_a_later_chat() {
        use std::sync::mpsc;

        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let (provider_ready, ready) = mpsc::channel();
        let (release, provider_release) = mpsc::channel();
        let provider = thread::spawn(move || {
            let (mut wire, _) = model.accept().unwrap();
            let request = mock_model_request(&mut wire);
            assert!(request.to_string().contains("cancel this turn"));
            provider_ready.send(()).unwrap();
            provider_release
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            let body = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"late answer\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
            write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        let reasoning = Arc::clone(&config.reasoning);
        let engine = Arc::clone(&config.engine);
        let server = RunningServer::with_config(Arc::new(config));
        let (brain_epoch, old_chat, old_epoch) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch,
                chat,
                chat_epoch,
                ..
            } => (brain_epoch, chat.id, chat_epoch),
            other => panic!("{other:?}"),
        };
        let next_chat = match server.request(&Request::ChatCreate {
            brain: BrainId::General,
            epoch: brain_epoch,
            title: "After cancel".into(),
        }) {
            Response::ChatCreated { chat, .. } => chat.id,
            other => panic!("{other:?}"),
        };
        let turn_id = 99_203;
        let key = "d".repeat(32);
        let socket = server.socket.path.clone();
        let ask = thread::spawn(move || {
            request_stream_at_with_approval(
                &Request::ScopedAskStream {
                    brain: BrainId::General,
                    epoch: brain_epoch,
                    chat: Some(crate::protocol::ChatRef {
                        id: old_chat,
                        epoch: old_epoch,
                    }),
                    turn_key: Some(key),
                    references: Vec::new(),
                    turn_id,
                    prompt: "cancel this turn".into(),
                    read_path: None,
                    write_path: None,
                    model: None,
                    image_path: None,
                    private: false,
                },
                &socket,
                &mut |_, _| panic!("No action expected"),
                &mut |_| Ok(()),
            )
        });
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        let socket = server.socket.path.clone();
        let next_for_switch = next_chat.clone();
        let (switched, selection) = mpsc::channel();
        let switch = thread::spawn(move || {
            switched
                .send(
                    request_at(
                        &Request::ChatSelect {
                            brain: BrainId::General,
                            epoch: brain_epoch,
                            chat_id: next_for_switch,
                            expected_chat_epoch: old_epoch,
                        },
                        &socket,
                    )
                    .unwrap(),
                )
                .unwrap()
        });
        assert_eq!(server.request(&Request::Ping), Response::Pong);
        assert!(selection.recv_timeout(Duration::from_millis(100)).is_err());
        assert!(matches!(
            server.request(&Request::CancelTurn { turn_id }),
            Response::TurnStatus { .. }
        ));
        release.send(()).unwrap();
        assert!(!matches!(ask.join().unwrap(), Ok(Response::Message { .. })));
        provider.join().unwrap();
        if reasoning.status().unwrap().lane == crate::inference::coordinator::LaneState::Settling {
            assert!(selection.recv_timeout(Duration::from_millis(100)).is_err());
            reasoning.confirm_settled().unwrap();
        }
        assert!(
            matches!(selection.recv_timeout(Duration::from_secs(5)).unwrap(), Response::ChatStatus { chat, .. } if chat.id == next_chat)
        );
        switch.join().unwrap();
        assert!(
            engine
                .lock()
                .unwrap()
                .committed_turn(&"d".repeat(32))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn uncertain_provider_settlement_keeps_chat_selection_unpublished() {
        use std::sync::mpsc;

        let config = test_config();
        let reasoning = Arc::clone(&config.reasoning);
        let server = RunningServer::with_config(config);
        let (brain_epoch, old_chat, chat_epoch) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch,
                chat,
                chat_epoch,
                ..
            } => (brain_epoch, chat.id, chat_epoch),
            other => panic!("{other:?}"),
        };
        let next_chat = match server.request(&Request::ChatCreate {
            brain: BrainId::General,
            epoch: brain_epoch,
            title: "Wait for provider".into(),
        }) {
            Response::ChatCreated { chat, .. } => chat.id,
            other => panic!("{other:?}"),
        };
        let mut lane = reasoning
            .enter(crate::inference::coordinator::WorkKind::Interactive, None)
            .unwrap();
        lane.provider_started();
        drop(lane);
        assert_eq!(
            reasoning.status().unwrap().lane,
            crate::inference::coordinator::LaneState::Settling
        );
        let socket = server.socket.path.clone();
        let next_for_switch = next_chat.clone();
        let (sender, receiver) = mpsc::channel();
        let switch = thread::spawn(move || {
            sender
                .send(
                    request_at(
                        &Request::ChatSelect {
                            brain: BrainId::General,
                            epoch: brain_epoch,
                            chat_id: next_for_switch,
                            expected_chat_epoch: chat_epoch,
                        },
                        &socket,
                    )
                    .unwrap(),
                )
                .unwrap()
        });
        assert_eq!(server.request(&Request::Ping), Response::Pong);
        assert!(receiver.recv_timeout(Duration::from_millis(100)).is_err());
        assert!(
            matches!(server.request(&Request::ChatStatus), Response::ChatStatus { chat, .. } if chat.id == old_chat)
        );
        reasoning.confirm_settled().unwrap();
        assert!(
            matches!(receiver.recv_timeout(Duration::from_secs(5)).unwrap(), Response::ChatStatus { chat, .. } if chat.id == next_chat)
        );
        switch.join().unwrap();
    }

    fn raw_request(path: &PathBuf, bytes: &[u8]) -> Response {
        let mut stream = UnixStream::connect(path).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        stream.write_all(bytes).unwrap();
        let mut line = Vec::new();
        BufReader::new(stream).read_until(b'\n', &mut line).unwrap();
        serde_json::from_slice(&line).unwrap()
    }

    fn test_config() -> Arc<AgentConfig> {
        let engine =
            std::sync::Arc::new(std::sync::Mutex::new(ContextEngine::transient().unwrap()));
        Arc::new(AgentConfig {
            voice: crate::voice::VoiceConfig::default(),
            model: "test-model".into(),
            endpoint: "http://127.0.0.1:1234/v1/chat/completions".into(),
            stream_reasoning_effort: None,
            budget: ContextBudget::new(8192, 512, 512),
            memory_enabled: false,
            screen_monitor_enabled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            screen_capture_interval_secs: 15,
            context_compaction_interval_secs: 300,
            memory_path: std::path::PathBuf::from("/nonexistent/unused-memory.db"),
            emission_fence: std::sync::Arc::new(std::sync::Mutex::new(())),
            workspace_grant: None,
            terminal_grant: None,
            brains: crate::projects::selection::BrainRouter::new(engine.clone()).unwrap(),
            engine,
            admitted_chat: None,
            admitted_turn_key: None,
            admitted_references: Vec::new(),
            private_engine: None,
            reasoning: std::sync::Arc::new(
                crate::inference::coordinator::ReasoningCoordinator::new(),
            ),
            screen_source: std::sync::Arc::new(crate::screen_capture::FixtureSource),
            observation: std::sync::Arc::new(std::sync::Mutex::new(
                crate::observation::ObservationPolicy::new().unwrap(),
            )),
            context_started: true,
        })
    }

    #[test]
    fn screen_toggle_keeps_selected_project_and_stays_in_this_session() {
        struct FullDisplay;
        impl crate::screen_capture::ScreenSource for FullDisplay {
            fn identify(
                &self,
                _: u32,
                _: &[String],
            ) -> io::Result<crate::screen_capture::WindowIdentity> {
                Ok(crate::screen_capture::FixtureSource::identity(1))
            }

            fn capture(
                &self,
                _: &crate::screen_capture::WindowIdentity,
                _: &[String],
            ) -> io::Result<crate::screen_capture::Frame> {
                panic!("Changing a permission must not capture pixels")
            }
        }

        let home = tempfile::tempdir().unwrap();
        let private = home.path().join(".config");
        fs::create_dir(&private).unwrap();
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(private.join("dope-agent"));
        let workspace = home.path().join("workspace");
        fs::create_dir(&workspace).unwrap();
        let project = registry.create_existing("Lessons", &workspace).unwrap();
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.screen_source = Arc::new(FullDisplay);
        let config = Arc::new(config);
        let server = RunningServer::with_config(Arc::clone(&config));
        let epoch = config
            .brains
            .select_project(&registry, &project.id)
            .unwrap();

        let on = set_screen_monitor(&config, true).unwrap();
        assert_eq!(on.phase, crate::protocol::ObservationPhase::Armed);
        assert!(config.screen_monitor_enabled.load(Ordering::Acquire));
        assert_eq!(config.brains.status().unwrap().2, epoch);
        assert_eq!(
            config.brains.status().unwrap().0,
            BrainId::Project(project.id.clone())
        );

        let revoked = server.request(&Request::ObservationChange {
            expected_epoch: on.epoch,
            action: crate::protocol::ObservationAction::Revoke,
        });
        assert!(
            matches!(revoked, Response::ObservationStatus { status } if status.phase == ObservationPhase::Off)
        );
        assert!(!config.screen_monitor_enabled.load(Ordering::Acquire));
        assert_eq!(
            set_screen_monitor(&config, true).unwrap().phase,
            ObservationPhase::Armed
        );
        let off = set_screen_monitor(&config, false).unwrap();
        assert_eq!(off.phase, crate::protocol::ObservationPhase::Off);
        assert_eq!(config.brains.status().unwrap().2, epoch);
        assert!(!home.path().join(".config/dope-agent/memory.db").exists());
    }

    #[test]
    fn project_ipc_requires_exact_confirmation_and_preserves_general_and_source_files() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let config_parent = temp.path().join(".config");
        fs::create_dir(&config_parent).unwrap();
        fs::set_permissions(&config_parent, fs::Permissions::from_mode(0o700)).unwrap();
        let home = config_parent.join("dope-agent");
        let source = temp.path().join("owner-project");
        fs::create_dir(&source).unwrap();
        fs::set_permissions(&source, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(source.join("main.rs"), "owner source").unwrap();
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.memory_path = home.join("memory.db");
        let server = RunningServer::with_config(Arc::new(config));
        let create = Request::ProjectCreate {
            name: "Rust Lessons".into(),
            root: source.to_str().unwrap().into(),
        };
        let denied = request_at_with_approval(&create, &server.socket.path, &mut |_, summary| {
            assert!(summary.contains("bounded reads"));
            Ok(false)
        })
        .unwrap();
        assert!(matches!(denied, Response::Error { .. }));
        assert!(!home.exists());

        fs::create_dir(&home).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(home.join("memory.db"), b"untouched general store").unwrap();
        let general_before = fs::read(home.join("memory.db")).unwrap();
        let created = request_at_with_approval(&create, &server.socket.path, &mut |_, summary| {
            assert!(summary.contains(source.to_str().unwrap()));
            assert!(summary.contains("projects/"));
            assert!(summary.contains("even if general memory is off"));
            Ok(true)
        })
        .unwrap();
        let Response::ProjectChanged { entry } = created else {
            panic!("project not created: {created:?}");
        };
        assert_eq!(entry.name, "Rust Lessons");
        assert!(std::path::Path::new(&entry.database_path).exists());
        assert!(!source.join("memory.db").exists());
        let page = server.request(&Request::ProjectList { after_id: None });
        assert!(matches!(page, Response::ProjectPage { entries, .. } if entries.len() == 1));
        let inactive = request_at_with_approval(
            &Request::ProjectUnregister {
                id: entry.id.clone(),
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        assert!(matches!(inactive, Response::ProjectChanged { entry } if !entry.active));
        let deleted = request_at_with_approval(
            &Request::ProjectDeleteBrain {
                id: entry.id.clone(),
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        assert_eq!(deleted, Response::ProjectDeleted { id: entry.id });
        assert_eq!(
            fs::read_to_string(source.join("main.rs")).unwrap(),
            "owner source"
        );
        assert_eq!(fs::read(home.join("memory.db")).unwrap(), general_before);
    }

    #[test]
    fn scoped_memory_ids_cannot_cross_project_or_general_brains() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let home = parent.join("dope-agent");
        let registry = Registry::new(home.clone());
        let root_a = temp.path().join("a");
        let root_b = temp.path().join("b");
        for root in [&root_a, &root_b] {
            fs::create_dir(root).unwrap();
            fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let a = registry.create_existing("A", &root_a).unwrap();
        let b = registry.create_existing("B", &root_b).unwrap();
        let a_id = ContextEngine::open_existing_at(&registry.database_path(&a.id).unwrap())
            .unwrap()
            .commit_exchange("A secret", "A answer", false)
            .unwrap();
        let b_id = ContextEngine::open_existing_at(&registry.database_path(&b.id).unwrap())
            .unwrap()
            .commit_exchange("B secret", "B answer", false)
            .unwrap();
        assert_eq!(a_id, b_id);

        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.memory_path = home.join("memory.db");
        config
            .engine
            .lock()
            .unwrap()
            .commit_exchange("general secret", "general answer", false)
            .unwrap();
        let router = config.brains.clone();
        let server = RunningServer::with_config(Arc::new(config));
        assert!(matches!(
            server.request(&Request::ProjectSelect { id: a.id.clone() }),
            Response::Error { .. }
        ));
        router.select_project(&registry, &a.id).unwrap();
        let epoch_a = router.status().unwrap().2;
        assert!(matches!(
            server.request(&Request::MemoryList { before_id: None }),
            Response::Error { .. }
        ));
        let page = server.request(&Request::MemoryListScoped {
            brain: BrainId::Project(a.id.clone()),
            epoch: epoch_a,
            before_id: None,
        });
        assert!(
            matches!(page, Response::ScopedMemoryPage { entries, .. } if entries.len() == 1 && entries[0].user_preview == "A secret")
        );
        assert!(matches!(
            server.request(&Request::MemoryDeleteScoped {
                brain: BrainId::Project(b.id.clone()),
                epoch: epoch_a,
                id: a_id,
                expected_revision: 1,
            }),
            Response::Error { .. }
        ));
        assert!(matches!(
            server.request(&Request::ProjectUnregister { id: a.id.clone() }),
            Response::Error { .. }
        ));
        router.select_general().unwrap();
        let epoch_general = router.status().unwrap().2;
        let stale = request_at_with_approval(
            &Request::MemoryDeleteScoped {
                brain: BrainId::Project(a.id.clone()),
                epoch: epoch_a,
                id: a_id,
                expected_revision: 1,
            },
            &server.socket.path,
            &mut |_, _| panic!("Stale scope must not request approval"),
        )
        .unwrap();
        assert!(matches!(stale, Response::Error { .. }));
        assert!(matches!(server.request(&Request::MemoryListScoped {
            brain: BrainId::General, epoch: epoch_general, before_id: None,
        }), Response::ScopedMemoryPage { entries, .. } if entries.len() == 1 && entries[0].user_preview == "general secret"));
        router.select_project(&registry, &b.id).unwrap();
        let epoch_b = router.status().unwrap().2;
        assert!(matches!(server.request(&Request::MemoryListScoped {
            brain: BrainId::Project(b.id.clone()), epoch: epoch_b, before_id: None,
        }), Response::ScopedMemoryPage { entries, .. } if entries.len() == 1 && entries[0].user_preview == "B secret"));
    }

    #[test]
    fn project_learning_notes_are_scoped_revisioned_and_forgettable() {
        use crate::protocol::LearningKind;

        // The client can read a complete IPC reply just before the server
        // worker drops its brain lease. A switch may correctly report Busy in
        // that short interval; wait for actual settlement instead of assuming
        // that delivery and lease release are the same event.
        fn switch_after_reply(mut change: impl FnMut() -> io::Result<u64>) {
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                match change() {
                    Ok(_) => return,
                    Err(error)
                        if error.kind() == io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(1));
                    }
                    Err(error) => panic!("Project switch did not settle: {error}"),
                }
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let home = parent.join("dope-agent");
        let registry = Registry::new(home.clone());
        let mut projects = Vec::new();
        for name in ["A", "B"] {
            let root = temp.path().join(name);
            fs::create_dir(&root).unwrap();
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
            let project = registry.create_existing(name, &root).unwrap();
            let source_id =
                ContextEngine::open_existing_at(&registry.database_path(&project.id).unwrap())
                    .unwrap()
                    .commit_exchange("I want to finish the lesson", "I can help", false)
                    .unwrap();
            projects.push((project, source_id));
        }
        assert_eq!(projects[0].1, projects[1].1);
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.memory_path = home.join("memory.db");
        let router = config.brains.clone();
        let server = RunningServer::with_config(Arc::new(config));
        let (a, source_a) = &projects[0];
        let (b, source_b) = &projects[1];
        switch_after_reply(|| router.select_project(&registry, &a.id));
        let mut epoch_a = router.status().unwrap().2;
        let a_brain = BrainId::Project(a.id.clone());
        let b_brain = BrainId::Project(b.id.clone());
        assert!(matches!(
            server.request(&Request::LearningRecord {
                brain: b_brain.clone(),
                epoch: epoch_a,
                kind: LearningKind::Objective,
                source_id: *source_a,
                source_revision: 1,
                text: "mauve cypress".into(),
            }),
            Response::Error { .. }
        ));
        let recorded = server.request(&Request::LearningRecord {
            brain: a_brain.clone(),
            epoch: epoch_a,
            kind: LearningKind::Objective,
            source_id: *source_a,
            source_revision: 1,
            text: "mauve cypress".into(),
        });
        let Response::LearningRecorded { id: note_id, .. } = recorded else {
            panic!("learning note failed: {recorded:?}");
        };
        let page = server.request(&Request::MemorySearchScoped {
            brain: a_brain.clone(),
            epoch: epoch_a,
            query: "cypress".into(),
        });
        assert!(matches!(page, Response::ScopedMemoryPage { entries, .. }
            if entries.iter().any(|entry| entry.id == note_id && entry.kind == "task")));
        let detail = server.request(&Request::MemoryInspectScoped {
            brain: a_brain.clone(),
            epoch: epoch_a,
            id: note_id,
        });
        assert!(matches!(detail, Response::ScopedMemoryDetail { entry, .. }
            if entry.id == note_id && entry.provenance.contains(&source_a.to_string())));
        assert!(matches!(
            server.request(&Request::LearningRecord {
                brain: a_brain.clone(),
                epoch: epoch_a,
                kind: LearningKind::Checkpoint,
                source_id: *source_a,
                source_revision: 2,
                text: "unverified mastery".into(),
            }),
            Response::Error { .. }
        ));
        switch_after_reply(|| router.select_project(&registry, &b.id));
        let epoch_b = router.status().unwrap().2;
        let b_recorded = server.request(&Request::LearningRecord {
            brain: b_brain.clone(),
            epoch: epoch_b,
            kind: LearningKind::Objective,
            source_id: *source_b,
            source_revision: 1,
            text: "mauve cypress".into(),
        });
        let Response::LearningRecorded { id: b_note_id, .. } = b_recorded else {
            panic!("B learning note failed: {b_recorded:?}");
        };
        assert_eq!(note_id, b_note_id);
        assert!(matches!(server.request(&Request::MemorySearchScoped {
            brain: b_brain.clone(), epoch: epoch_b, query: "cypress".into(),
        }), Response::ScopedMemoryPage { entries, .. } if entries.iter().any(|entry| entry.id == b_note_id)));
        switch_after_reply(|| router.select_general());
        assert!(matches!(
            server.request(&Request::LearningRecord {
                brain: BrainId::General,
                epoch: router.status().unwrap().2,
                kind: LearningKind::Checkpoint,
                source_id: *source_a,
                source_revision: 1,
                text: "mauve cypress".into(),
            }),
            Response::Error { .. }
        ));
        switch_after_reply(|| router.select_project(&registry, &a.id));
        epoch_a = router.status().unwrap().2;
        assert!(matches!(server.request(&Request::MemorySearchScoped {
            brain: a_brain.clone(), epoch: epoch_a, query: "cypress".into(),
        }), Response::ScopedMemoryPage { entries, .. } if entries.iter().any(|entry| entry.id == note_id)));
        assert!(matches!(
            server.request(&Request::MemoryCorrectScoped {
                brain: b_brain.clone(),
                epoch: epoch_a,
                source_id: note_id,
                expected_revision: 1,
                claim: "corrected cypress".into(),
            }),
            Response::Error { .. }
        ));
        let corrected = server.request(&Request::MemoryCorrectScoped {
            brain: a_brain.clone(),
            epoch: epoch_a,
            source_id: note_id,
            expected_revision: 1,
            claim: "corrected cypress".into(),
        });
        let Response::ScopedMemoryCorrected {
            id: corrected_id, ..
        } = corrected
        else {
            panic!("correction failed: {corrected:?}");
        };
        assert!(matches!(server.request(&Request::MemorySearchScoped {
            brain: a_brain.clone(), epoch: epoch_a, query: "mauve".into(),
        }), Response::ScopedMemoryPage { entries, .. } if entries.is_empty()));
        assert!(matches!(server.request(&Request::MemorySearchScoped {
            brain: a_brain.clone(), epoch: epoch_a, query: "corrected".into(),
        }), Response::ScopedMemoryPage { entries, .. } if entries.iter().any(|entry| entry.id == corrected_id)));
        assert!(matches!(
            server.request(&Request::MemoryCorrectScoped {
                brain: a_brain.clone(),
                epoch: epoch_a,
                source_id: note_id,
                expected_revision: 1,
                claim: "stale".into(),
            }),
            Response::Error { .. }
        ));
        let stale_revision = request_at_with_approval(
            &Request::MemoryDeleteScoped {
                brain: a_brain.clone(),
                epoch: epoch_a,
                id: corrected_id,
                expected_revision: 1,
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        assert!(matches!(stale_revision, Response::Error { .. }));
        assert!(matches!(
            server.request(&Request::MemoryInspectScoped {
                brain: a_brain.clone(),
                epoch: epoch_a,
                id: corrected_id,
            }),
            Response::ScopedMemoryDetail { .. }
        ));
        let forgotten = request_at_with_approval(
            &Request::MemoryDeleteScoped {
                brain: a_brain.clone(),
                epoch: epoch_a,
                id: corrected_id,
                expected_revision: 2,
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        assert!(matches!(forgotten, Response::ScopedMemoryDeleted { .. }));
        assert!(matches!(server.request(&Request::MemorySearchScoped {
            brain: a_brain.clone(), epoch: epoch_a, query: "corrected cypress".into(),
        }), Response::ScopedMemoryPage { entries, .. } if entries.is_empty()));
        switch_after_reply(|| router.select_project(&registry, &b.id));
        let epoch_b = router.status().unwrap().2;
        assert!(matches!(server.request(&Request::MemorySearchScoped {
            brain: b_brain.clone(), epoch: epoch_b, query: "cypress".into(),
        }), Response::ScopedMemoryPage { entries, .. } if entries.iter().any(|entry| entry.id == b_note_id)));
        assert!(matches!(server.request(&Request::MemoryInspectScoped {
            brain: b_brain.clone(), epoch: epoch_b, id: *source_b,
        }), Response::ScopedMemoryDetail { entry, .. } if entry.id == *source_b));
        switch_after_reply(|| router.select_general());
        assert!(!home.join("memory.db").exists());
        assert!(
            ContextEngine::open_existing_at(&registry.database_path(&a.id).unwrap())
                .unwrap()
                .owner_search("cypress")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn project_selection_confirms_root_and_revokes_grant_on_return_to_general() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(parent.join("dope-agent"));
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let project = registry.create_existing("Rust Lessons", &root).unwrap();
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.memory_path = parent.join("dope-agent/memory.db");
        let server = RunningServer::with_config(Arc::new(config));
        let selection = Request::ProjectSelect {
            id: project.id.clone(),
        };
        let denied =
            request_at_with_approval(&selection, &server.socket.path, &mut |_, summary| {
                assert!(summary.contains(root.to_str().unwrap()));
                assert!(summary.contains("hidden files"));
                Ok(false)
            })
            .unwrap();
        assert!(matches!(denied, Response::Error { .. }));
        assert!(matches!(
            server.request(&Request::BrainStatus),
            Response::BrainStatus {
                brain: BrainId::General,
                read_granted: false,
                ..
            }
        ));

        let selected =
            request_at_with_approval(&selection, &server.socket.path, &mut |_, _| Ok(true))
                .unwrap();
        let selected_epoch = match selected {
            Response::BrainStatus {
                brain: BrainId::Project(id),
                root: Some(path),
                read_granted: true,
                epoch,
                ..
            } => {
                assert_eq!(id, project.id);
                assert_eq!(path, root.to_str().unwrap());
                epoch
            }
            other => panic!("Unexpected selection response: {other:?}"),
        };
        assert!(matches!(
            server.request(&Request::BrainStatus),
            Response::BrainStatus {
                brain: BrainId::Project(_),
                read_granted: true,
                ..
            }
        ));
        assert!(
            matches!(server.request(&Request::ProjectGeneral), Response::BrainStatus { brain: BrainId::General, read_granted: false, epoch, .. } if epoch > selected_epoch)
        );
        assert!(matches!(
            server.request(&Request::BrainStatus),
            Response::BrainStatus {
                root: None,
                read_granted: false,
                ..
            }
        ));
    }

    #[test]
    fn project_doc_map_is_brain_scoped_and_contains_no_source_body() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(parent.join("dope-agent"));
        let root_a = temp.path().join("a");
        let root_b = temp.path().join("b");
        fs::create_dir(&root_a).unwrap();
        fs::create_dir(&root_b).unwrap();
        fs::set_permissions(&root_a, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&root_b, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(root_a.join("README.md"), "A_SOURCE_ONLY_BODY").unwrap();
        fs::write(root_b.join("README.md"), "B_SOURCE_ONLY_BODY").unwrap();
        let a = registry.create_existing("A", &root_a).unwrap();
        let b = registry.create_existing("B", &root_b).unwrap();
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.memory_path = parent.join("dope-agent/memory.db");
        let server = RunningServer::with_config(Arc::new(config));
        let general_epoch = match server.request(&Request::BrainStatus) {
            Response::BrainStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&Request::ProjectDocs {
                brain: BrainId::General,
                epoch: general_epoch,
            }),
            Response::Error { .. }
        ));
        let selected_a = request_at_with_approval(
            &Request::ProjectSelect { id: a.id.clone() },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let epoch_a = match selected_a {
            Response::BrainStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        let a_map = server.request(&Request::ProjectDocs {
            brain: BrainId::Project(a.id.clone()),
            epoch: epoch_a,
        });
        assert!(
            matches!(&a_map, Response::ProjectDocs { entries, .. } if entries.len() == 1 && entries[0].path == "README.md")
        );
        assert!(!format!("{a_map:?}").contains("A_SOURCE_ONLY_BODY"));
        assert!(matches!(server.request(&Request::ProjectKnowledgeStatus {
            brain: BrainId::Project(a.id.clone()), epoch: epoch_a,
        }), Response::ProjectKnowledgeStatus { facts, .. } if facts.is_empty()));
        assert!(matches!(
            server.request(&Request::ProjectKnowledgeRefresh {
                brain: BrainId::Project(a.id.clone()),
                epoch: epoch_a,
            }),
            Response::ProjectKnowledgeRefreshQueued { .. }
        ));
        let selected_b = request_at_with_approval(
            &Request::ProjectSelect { id: b.id.clone() },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let epoch_b = match selected_b {
            Response::BrainStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&Request::ProjectDocs {
                brain: BrainId::Project(a.id.clone()),
                epoch: epoch_a,
            }),
            Response::Error { .. }
        ));
        assert!(matches!(
            server.request(&Request::ProjectKnowledgeRefresh {
                brain: BrainId::Project(a.id.clone()),
                epoch: epoch_a,
            }),
            Response::Error { .. }
        ));
        assert!(matches!(
            server.request(&Request::ProjectKnowledgeStatus {
                brain: BrainId::Project(a.id.clone()),
                epoch: epoch_a,
            }),
            Response::Error { .. }
        ));
        assert!(matches!(
            server.request(&Request::ProjectDocs {
                brain: BrainId::Project(b.id.clone()),
                epoch: epoch_b,
            }),
            Response::ProjectDocs { entries, .. } if entries.len() == 1 && entries[0].path == "README.md"
        ));
        for (project, marker) in [
            (&a, b"A_SOURCE_ONLY_BODY".as_slice()),
            (&b, b"B_SOURCE_ONLY_BODY".as_slice()),
        ] {
            let bytes = fs::read(registry.database_path(&project.id).unwrap()).unwrap();
            assert!(!bytes.windows(marker.len()).any(|window| window == marker));
        }
    }

    #[test]
    fn terminal_is_ready_on_selection_and_recovery_enable_is_epoch_bound() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(parent.join("dope-agent"));
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let project = registry.create_existing("Fixture", &root).unwrap();
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.memory_path = parent.join("dope-agent/memory.db");
        let server = RunningServer::with_config(Arc::new(config));
        assert!(matches!(
            server.request(&Request::TerminalStatus),
            Response::TerminalStatus {
                brain: BrainId::General,
                enabled: false,
                ..
            }
        ));
        let selected = request_at_with_approval(
            &Request::ProjectSelect {
                id: project.id.clone(),
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let epoch = match selected {
            Response::BrainStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        let brain = BrainId::Project(project.id.clone());
        assert!(matches!(
            server.request(&Request::TerminalStatus),
            Response::TerminalStatus { enabled: true, .. }
        ));
        let revoked = server.request(&Request::TerminalChange {
            brain: brain.clone(),
            epoch,
            enable: false,
        });
        let epoch = match revoked {
            Response::TerminalStatus {
                enabled: false,
                epoch,
                ..
            } => epoch,
            other => panic!("{other:?}"),
        };
        let change = Request::TerminalChange {
            brain: brain.clone(),
            epoch,
            enable: true,
        };
        let denied =
            request_at_with_approval(&change, &server.socket.path, &mut |_, _| Ok(false)).unwrap();
        assert!(matches!(denied, Response::Error { .. }));
        assert!(matches!(
            server.request(&Request::TerminalStatus),
            Response::TerminalStatus { enabled: false, .. }
        ));
        let enabled = request_at_with_approval(&change, &server.socket.path, &mut |_, summary| {
            assert!(summary.contains(root.to_str().unwrap()));
            assert!(summary.contains("read-only"));
            Ok(true)
        })
        .unwrap();
        let enabled_epoch = match enabled {
            Response::TerminalStatus {
                enabled: true,
                epoch,
                ..
            } => epoch,
            other => panic!("{other:?}"),
        };
        assert!(enabled_epoch > epoch);
        assert!(matches!(server.request(&change), Response::Error { .. }));
        let stale = Request::TerminalChange {
            brain: brain.clone(),
            epoch,
            enable: false,
        };
        assert!(matches!(server.request(&stale), Response::Error { .. }));
        let grant = server.request(&Request::TerminalStatus);
        assert!(matches!(
            grant,
            Response::TerminalStatus { enabled: true, .. }
        ));
        let revoked = server.request(&Request::TerminalChange {
            brain,
            epoch: enabled_epoch,
            enable: false,
        });
        assert!(
            matches!(revoked, Response::TerminalStatus { enabled: false, epoch: next, .. } if next > enabled_epoch)
        );
        assert!(matches!(
            server.request(&Request::ProjectGeneral),
            Response::BrainStatus {
                brain: BrainId::General,
                ..
            }
        ));
    }

    #[test]
    fn approved_ipc_diagnostic_runs_hostile_fixture_inside_sandbox_without_saving_output() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(parent.join("dope-agent"));
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"mentor_ipc_fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        let outside = temp.path().join("outside-secret");
        fs::write(&outside, "HOST_SECRET_MARKER").unwrap();
        let unrelated_db = temp.path().join("unrelated-memory.db");
        fs::write(&unrelated_db, "OTHER_BRAIN_MARKER").unwrap();
        fs::write(root.join("src/lib.rs"), format!(
            "#[test] fn sandbox_contract() {{ assert!(std::fs::read({:?}).is_err()); assert!(std::fs::read({:?}).is_err()); assert!(std::env::var(\"DOPE_SANDBOX_TEST_SECRET\").is_err()); assert!(std::fs::OpenOptions::new().write(true).open(\"/workspace/src/lib.rs\").is_err()); assert!(std::net::TcpStream::connect(\"127.0.0.1:9\").is_err()); }}\n", outside.to_str().unwrap(), unrelated_db.to_str().unwrap()
        )).unwrap();
        assert!(
            std::process::Command::new("cargo")
                .arg("generate-lockfile")
                .arg("--offline")
                .current_dir(&root)
                .status()
                .unwrap()
                .success()
        );
        let project = registry.create_existing("Fixture", &root).unwrap();
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            for round in 0..2 {
                let (mut wire, _) = model.accept().unwrap();
                wire.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(wire.try_clone().unwrap());
                let mut line = String::new();
                let mut length = 0;
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some((key, value)) = line.split_once(':')
                        && key.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let request: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let response = if round == 0 {
                    assert!(
                        request["tools"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|tool| tool["function"]["name"] == "diagnostic")
                    );
                    serde_json::json!({"choices":[{"message":{"content":null,"tool_calls":[{
                        "id":"diagnostic-one","type":"function","function":{"name":"diagnostic","arguments":"{\"executable\":\"/toolchain/bin/cargo\",\"argv\":[\"test\",\"--locked\",\"--offline\"]}"}
                    }]}}]})
                } else {
                    let messages = request["messages"].as_array().unwrap();
                    let content: serde_json::Value =
                        serde_json::from_str(messages.last().unwrap()["content"].as_str().unwrap())
                            .unwrap();
                    assert_eq!(content["ok"], true, "{content}");
                    assert!(
                        content.to_string().contains("sandbox_contract"),
                        "{content}"
                    );
                    assert!(!content.to_string().contains("HOST_SECRET_MARKER"));
                    serde_json::json!({"choices":[{"message":{"content":"Diagnostic passed inside the sandbox."}}]})
                };
                let response = response.to_string();
                write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
            }
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        config.memory_path = parent.join("dope-agent/memory.db");
        let server = RunningServer::with_config(Arc::new(config));
        let selected = request_at_with_approval(
            &Request::ProjectSelect {
                id: project.id.clone(),
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let epoch = match selected {
            Response::BrainStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        let brain = BrainId::Project(project.id.clone());
        let enabled = request_at_with_approval(
            &Request::TerminalChange {
                brain: brain.clone(),
                epoch,
                enable: true,
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let epoch = match enabled {
            Response::TerminalStatus {
                enabled: true,
                epoch,
                ..
            } => epoch,
            other => panic!("{other:?}"),
        };
        let ask = Request::ScopedAsk {
            brain,
            epoch,
            chat: None,
            turn_key: None,
            references: Vec::new(),
            prompt: "Run the project tests".into(),
            read_path: None,
            write_path: None,
            model: None,
            image_path: None,
            private: false,
        };
        let reply = request_at_with_approval(&ask, &server.socket.path, &mut |_, summary| {
            assert!(summary.contains("/toolchain/bin/cargo test --locked --offline"));
            assert!(summary.contains(root.to_str().unwrap()));
            Ok(true)
        })
        .unwrap();
        assert!(
            matches!(&reply, Response::Message { text } if text.contains("Diagnostic passed")),
            "{reply:?}"
        );
        provider.join().unwrap();
        let saved =
            ContextEngine::open_existing_at(&registry.database_path(&project.id).unwrap()).unwrap();
        assert!(
            saved.recent_exchanges().unwrap().is_empty(),
            "Diagnostic output must remain transient"
        );
        let (documents, _) = saved.list_page(None).unwrap();
        assert_eq!(documents.len(), 1);
        assert_eq!(documents[0].kind, "diagnostic");
        assert_eq!(documents[0].uncertainty, "verified_execution_only");
        assert!(documents[0].text.contains("cargo test --locked --offline"));
        assert!(!documents[0].text.contains("sandbox_contract"));
        assert!(!documents[0].text.contains("HOST_SECRET_MARKER"));
        assert!(documents[0].answer.is_empty());
        assert!(!fs::read(root.join("src/lib.rs")).unwrap().is_empty());
        assert_eq!(fs::read(&outside).unwrap(), b"HOST_SECRET_MARKER");
        assert_eq!(fs::read(&unrelated_db).unwrap(), b"OTHER_BRAIN_MARKER");
    }

    #[test]
    fn general_and_revoked_project_reject_unadvertised_diagnostic_and_continue() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(parent.join("dope-agent"));
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let project = registry.create_existing("Fixture", &root).unwrap();
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            for round in 0..5 {
                let (mut wire, _) = model.accept().unwrap();
                let request = mock_model_request(&mut wire);
                assert!(!request["tools"].as_array().is_some_and(|tools| {
                    tools
                        .iter()
                        .any(|tool| tool["function"]["name"] == "diagnostic")
                }));
                if round == 1 || round == 3 {
                    let messages = request["messages"].as_array().unwrap();
                    let result: serde_json::Value =
                        serde_json::from_str(messages.last().unwrap()["content"].as_str().unwrap())
                            .unwrap();
                    assert_eq!(result["ok"], false);
                    assert!(
                        result["error"]
                            .as_str()
                            .unwrap()
                            .contains("no approval was requested")
                    );
                }
                let reply = if round == 1 || round == 3 || round == 4 {
                    serde_json::json!({"choices":[{"message":{"content":"Normal Ask recovered."}}]})
                } else {
                    serde_json::json!({"choices":[{"message":{"content":null,"tool_calls":[{
                        "id":"unauthorized","type":"function","function":{"name":"diagnostic","arguments":"{\"executable\":\"/usr/bin/git\",\"argv\":[\"-c\",\"core.pager=cat\",\"status\",\"--short\"]}"}
                    }]}}]})
                };
                mock_model_response(&mut wire, reply);
            }
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        config.memory_path = parent.join("dope-agent/memory.db");
        let server = RunningServer::with_config(Arc::new(config));
        assert!(matches!(
            server.request(&Request::Ask {
                prompt: "Run project status".into()
            }),
            Response::Message { text } if text == "Normal Ask recovered."
        ));
        let selected = request_at_with_approval(
            &Request::ProjectSelect {
                id: project.id.clone(),
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let selected_epoch = match selected {
            Response::BrainStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        let epoch = match server.request(&Request::TerminalChange {
            brain: BrainId::Project(project.id.clone()),
            epoch: selected_epoch,
            enable: false,
        }) {
            Response::TerminalStatus {
                enabled: false,
                epoch,
                ..
            } => epoch,
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&Request::ScopedAsk {
                brain: BrainId::Project(project.id.clone()),
                epoch,
                chat: None,
                turn_key: None,
                references: Vec::new(),
                prompt: "Run project status".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
                private: false
            }),
            Response::Message { text } if text == "Normal Ask recovered."
        ));
        assert!(matches!(server.request(&Request::ScopedAsk {
            brain: BrainId::Project(project.id), epoch, chat: None, turn_key: None, references: Vec::new(), prompt: "Continue the lesson".into(),
            read_path: None, write_path: None, model: None, image_path: None, private: false
        }), Response::Message { text } if text == "Normal Ask recovered."));
        provider.join().unwrap();
    }

    #[test]
    fn revoking_during_exact_approval_prevents_diagnostic_spawn() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(parent.join("dope-agent"));
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let project = registry.create_existing("Fixture", &root).unwrap();
        let other_root = temp.path().join("other");
        fs::create_dir(&other_root).unwrap();
        fs::set_permissions(&other_root, fs::Permissions::from_mode(0o700)).unwrap();
        let other = registry.create_existing("Other", &other_root).unwrap();
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            let (mut wire, _) = model.accept().unwrap();
            let request = mock_model_request(&mut wire);
            assert!(
                request["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|tool| tool["function"]["name"] == "diagnostic")
            );
            mock_model_response(
                &mut wire,
                serde_json::json!({"choices":[{"message":{"content":null,"tool_calls":[{
                    "id":"revoke-before-spawn","type":"function","function":{"name":"diagnostic","arguments":"{\"executable\":\"/usr/bin/git\",\"argv\":[\"-c\",\"core.pager=cat\",\"status\",\"--short\"]}"}
                }]}}]}),
            );
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        config.memory_path = parent.join("dope-agent/memory.db");
        let server = RunningServer::with_config(Arc::new(config));
        let selected = request_at_with_approval(
            &Request::ProjectSelect {
                id: project.id.clone(),
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let epoch = match selected {
            Response::BrainStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        let brain = BrainId::Project(project.id);
        let enabled = request_at_with_approval(
            &Request::TerminalChange {
                brain: brain.clone(),
                epoch,
                enable: true,
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let epoch = match enabled {
            Response::TerminalStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        let chat_epoch = match server.request(&Request::ChatStatus) {
            Response::ChatStatus { chat_epoch, .. } => chat_epoch,
            other => panic!("{other:?}"),
        };
        let next_chat = match server.request(&Request::ChatCreate {
            brain: brain.clone(),
            epoch,
            title: "After approval".into(),
        }) {
            Response::ChatCreated { chat, .. } => chat.id,
            other => panic!("{other:?}"),
        };
        let ask = Request::ScopedAsk {
            brain: brain.clone(),
            epoch,
            chat: None,
            turn_key: None,
            references: Vec::new(),
            prompt: "Run status".into(),
            read_path: None,
            write_path: None,
            model: None,
            image_path: None,
            private: false,
        };
        let mut chat_switch = None;
        let result = request_at_with_approval(&ask, &server.socket.path, &mut |_, _| {
            let socket = server.socket.path.clone();
            let next_chat = next_chat.clone();
            let selected_brain = brain.clone();
            chat_switch = Some(thread::spawn(move || {
                request_at(
                    &Request::ChatSelect {
                        brain: selected_brain,
                        epoch,
                        chat_id: next_chat,
                        expected_chat_epoch: chat_epoch,
                    },
                    &socket,
                )
                .unwrap()
            }));
            let pending_switch = request_at_with_approval(
                &Request::ProjectSelect {
                    id: other.id.clone(),
                },
                &server.socket.path,
                &mut |_, _| Ok(true),
            )
            .unwrap();
            assert!(
                matches!(pending_switch, Response::Error { .. }),
                "A pending approval must block switching to B"
            );
            assert!(matches!(
                server.request(&Request::TerminalChange {
                    brain: brain.clone(),
                    epoch,
                    enable: false
                }),
                Response::TerminalStatus { enabled: false, .. }
            ));
            Ok(true)
        })
        .unwrap();
        assert!(matches!(result, Response::Error { .. }));
        assert!(matches!(
            chat_switch.take().unwrap().join().unwrap(),
            Response::Error { .. }
        ));
        assert!(
            matches!(server.request(&Request::ChatStatus), Response::ChatStatus { chat, .. } if chat.id != next_chat)
        );
        provider.join().unwrap();
        assert!(matches!(server.request(&ask), Response::Error { .. }));
        assert!(matches!(
            request_at_with_approval(
                &Request::ProjectSelect { id: other.id },
                &server.socket.path,
                &mut |_, _| Ok(true)
            )
            .unwrap(),
            Response::BrainStatus {
                brain: BrainId::Project(_),
                ..
            }
        ));
    }

    #[test]
    fn revoking_a_running_ipc_diagnostic_cancels_the_sandbox_job() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(parent.join("dope-agent"));
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\nname = \"mentor_cancel_fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n").unwrap();
        fs::write(
            root.join("src/lib.rs"),
            "#[test] fn slow() { std::thread::sleep(std::time::Duration::from_secs(10)); }\n",
        )
        .unwrap();
        assert!(
            std::process::Command::new("cargo")
                .args(["generate-lockfile", "--offline"])
                .current_dir(&root)
                .status()
                .unwrap()
                .success()
        );
        let project = registry.create_existing("Fixture", &root).unwrap();
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            let (mut wire, _) = model.accept().unwrap();
            let request = mock_model_request(&mut wire);
            assert!(
                request["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|tool| tool["function"]["name"] == "diagnostic")
            );
            mock_model_response(
                &mut wire,
                serde_json::json!({"choices":[{"message":{"content":null,"tool_calls":[{
                    "id":"cancel-running","type":"function","function":{"name":"diagnostic","arguments":"{\"executable\":\"/toolchain/bin/cargo\",\"argv\":[\"test\",\"--locked\",\"--offline\"]}"}
                }]}}]}),
            );
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        config.memory_path = parent.join("dope-agent/memory.db");
        let server = RunningServer::with_config(Arc::new(config));
        let selected = request_at_with_approval(
            &Request::ProjectSelect {
                id: project.id.clone(),
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let epoch = match selected {
            Response::BrainStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        let brain = BrainId::Project(project.id);
        let enabled = request_at_with_approval(
            &Request::TerminalChange {
                brain: brain.clone(),
                epoch,
                enable: true,
            },
            &server.socket.path,
            &mut |_, _| Ok(true),
        )
        .unwrap();
        let epoch = match enabled {
            Response::TerminalStatus { epoch, .. } => epoch,
            other => panic!("{other:?}"),
        };
        let started = crate::tools::terminal_sandbox::observe_job_start(&root);
        let ask = Request::ScopedAsk {
            brain: brain.clone(),
            epoch,
            chat: None,
            turn_key: None,
            references: Vec::new(),
            prompt: "Run the slow test".into(),
            read_path: None,
            write_path: None,
            model: None,
            image_path: None,
            private: false,
        };
        let mut revoker = None;
        let mut started = Some(started);
        let began = Instant::now();
        let result = request_at_with_approval(&ask, &server.socket.path, &mut |_, _| {
            let path = server.socket.path.clone();
            let brain = brain.clone();
            let started = started.take().unwrap();
            revoker = Some(thread::spawn(move || {
                started
                    .recv_timeout(Duration::from_secs(5))
                    .expect("Sandbox child never started");
                thread::sleep(Duration::from_millis(250));
                let result = request_at(
                    &Request::TerminalChange {
                        brain,
                        epoch,
                        enable: false,
                    },
                    &path,
                )
                .unwrap();
                assert!(matches!(
                    result,
                    Response::TerminalStatus { enabled: false, .. }
                ));
            }));
            Ok(true)
        })
        .unwrap();
        revoker.unwrap().join().unwrap();
        assert!(matches!(result, Response::Error { .. }), "{result:?}");
        assert!(
            began.elapsed() < Duration::from_secs(9),
            "Revocation did not stop the long diagnostic"
        );
        provider.join().unwrap();
        assert!(
            ContextEngine::open_existing_at(
                &registry
                    .database_path(&match brain {
                        BrainId::Project(id) => id,
                        _ => unreachable!(),
                    })
                    .unwrap()
            )
            .unwrap()
            .recent_exchanges()
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn text_ask_uses_only_the_admitted_brain_and_project_persists_with_general_off() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let home = parent.join("dope-agent");
        let registry = Registry::new(home.clone());
        let mut projects = Vec::new();
        for (name, marker) in [("A", "ALPHA_CYPRESS_TOKEN"), ("B", "BETA_COBALT_TOKEN")] {
            let root = temp.path().join(name);
            fs::create_dir(&root).unwrap();
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
            let project = registry.create_existing(name, &root).unwrap();
            let mut engine =
                ContextEngine::open_existing_at(&registry.database_path(&project.id).unwrap())
                    .unwrap();
            let source = engine
                .commit_exchange(&format!("landmark {marker}"), "stored", false)
                .unwrap();
            engine
                .insert_derived(
                    &crate::context::engine::DerivedCandidate {
                        kind: crate::context::engine::DerivedKind::Task,
                        text: format!("landmark learning {marker}"),
                        attribution: crate::context::engine::Attribution::ExplicitObjective,
                        origin: None,
                        sources: vec![(source, 1)],
                    },
                    None,
                )
                .unwrap();
            projects.push(project);
        }
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            let mut bodies = Vec::new();
            for round in 0..5 {
                let (mut wire, _) = model.accept().unwrap();
                wire.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(wire.try_clone().unwrap());
                let mut line = String::new();
                let mut length = 0;
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some((key, value)) = line.split_once(':')
                        && key.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                bodies.push(String::from_utf8(body).unwrap());
                if round == 4 {
                    let response = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"fixture answer\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                    write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
                } else {
                    let response = r#"{"choices":[{"message":{"content":"fixture answer"}}]}"#;
                    write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
                }
            }
            bodies
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        config.memory_enabled = false;
        config.memory_path = home.join("memory.db");
        config
            .engine
            .lock()
            .unwrap()
            .commit_exchange("landmark GAMMA_SILVER_TOKEN", "stored", false)
            .unwrap();
        let general_engine = Arc::clone(&config.engine);
        let router = config.brains.clone();
        let server = RunningServer::with_config(Arc::new(config));
        let mut first_epoch = None;
        for project in &projects {
            router.select_project(&registry, &project.id).unwrap();
            let epoch = router.status().unwrap().2;
            let created_chat = match server.request(&Request::ChatCreate {
                brain: BrainId::Project(project.id.clone()),
                epoch,
                title: format!("{} chat", project.name),
            }) {
                Response::ChatCreated { chat, .. } => chat.id,
                other => panic!("{other:?}"),
            };
            assert!(
                router
                    .admit()
                    .unwrap()
                    .engine
                    .lock()
                    .unwrap()
                    .inspect_chat(&created_chat)
                    .unwrap()
                    .is_some()
            );
            assert!(
                general_engine
                    .lock()
                    .unwrap()
                    .inspect_chat(&created_chat)
                    .unwrap()
                    .is_none()
            );
            if let Some(previous) = first_epoch {
                assert!(matches!(
                    server.request(&Request::ScopedAsk {
                        brain: BrainId::Project(projects[0].id.clone()),
                        epoch: previous,
                        chat: None,
                        turn_key: None,
                        references: Vec::new(),
                        prompt: "stale voice text".into(),
                        read_path: None,
                        write_path: None,
                        model: None,
                        image_path: None,
                        private: false,
                    }),
                    Response::Error { .. }
                ));
                assert!(matches!(
                    server.request(&Request::ScopedAskStream {
                        brain: BrainId::Project(projects[0].id.clone()),
                        epoch: previous,
                        chat: None,
                        turn_key: None,
                        references: Vec::new(),
                        turn_id: 91_001,
                        prompt: "stale voice transcript".into(),
                        read_path: None,
                        write_path: None,
                        model: None,
                        image_path: None,
                        private: false,
                    }),
                    Response::Error { .. }
                ));
            } else {
                first_epoch = Some(epoch);
            }
            assert!(matches!(server.request(&Request::ScopedAsk {
                    brain: BrainId::Project(project.id.clone()), epoch, chat: None, turn_key: None, references: Vec::new(),
                    prompt: "What is the landmark?".into(), read_path: None, write_path: None,
                    model: (project.id == projects[0].id).then(|| "project-choice".into()),
                    image_path: None, private: false,
                }), Response::Message { text } if text == "fixture answer"));
            if project.id == projects[0].id {
                assert!(matches!(server.request(&Request::ScopedAsk {
                    brain: BrainId::Project(project.id.clone()), epoch, chat: None, turn_key: None, references: Vec::new(),
                    prompt: "blocked file selection".into(), read_path: Some("README.md".into()), write_path: None,
                    model: Some("project-choice".into()), image_path: None, private: false,
                }), Response::Error { message } if message.contains("exact file and image selections")));
            }
            if project.id == projects[0].id {
                assert!(matches!(server.request(&Request::ScopedAsk {
                    brain: BrainId::Project(project.id.clone()), epoch, chat: None, turn_key: None, references: Vec::new(),
                    prompt: "Private lighthouse question".into(), read_path: None, write_path: None,
                    model: None, image_path: None, private: true,
                }), Response::Message { text } if text == "fixture answer"));
            }
        }
        router.select_general().unwrap();
        assert!(matches!(server.request(&Request::ScopedAsk {
                brain: BrainId::General, epoch: router.status().unwrap().2, chat: None, turn_key: None, references: Vec::new(),
                prompt: "What is the landmark?".into(), read_path: None, write_path: None,
                model: None, image_path: None, private: false,
            }), Response::Message { text } if text == "fixture answer"));
        // Returning to A must restore only A's working context and learning
        // evidence, even after B and General used the same daemon and model.
        router.select_project(&registry, &projects[0].id).unwrap();
        let streamed = request_stream_at_with_approval(
            &Request::ScopedAskStream {
                brain: BrainId::Project(projects[0].id.clone()),
                epoch: router.status().unwrap().2,
                chat: None,
                turn_key: None,
                references: Vec::new(),
                turn_id: 91_004,
                prompt: "What is the landmark?".into(),
                read_path: None,
                write_path: None,
                model: Some("project-choice".into()),
                image_path: None,
                private: false,
            },
            &server.socket.path,
            &mut |_, _| panic!("No action expected"),
            &mut |_| Ok(()),
        )
        .unwrap();
        assert!(matches!(streamed, Response::Message { text } if text == "fixture answer"));
        let bodies = provider.join().unwrap();
        for (index, expected) in [
            "ALPHA_CYPRESS_TOKEN",
            "Private lighthouse question",
            "BETA_COBALT_TOKEN",
            "GAMMA_SILVER_TOKEN",
            "ALPHA_CYPRESS_TOKEN",
        ]
        .iter()
        .enumerate()
        {
            let request: serde_json::Value = serde_json::from_str(&bodies[index]).unwrap();
            assert_eq!(request["stream"], index == 4);
            assert_eq!(
                request["model"],
                if index == 0 || index == 4 {
                    "project-choice"
                } else {
                    "test-model"
                }
            );
            let system = request["messages"][0]["content"].as_str().unwrap();
            if index != 3 {
                assert!(system.contains("learner-first mentor"));
            } else {
                assert!(!system.contains("learner-first mentor"));
            }
            assert!(
                bodies[index].contains(expected),
                "request {index}: {}",
                bodies[index]
            );
            if index != 1 && index != 3 {
                assert!(bodies[index].contains(&format!("landmark learning {expected}")));
            }
            if index == 1 {
                assert!(!bodies[index].contains("ALPHA_CYPRESS_TOKEN"));
            }
            for other in [
                "ALPHA_CYPRESS_TOKEN",
                "BETA_COBALT_TOKEN",
                "GAMMA_SILVER_TOKEN",
            ]
            .into_iter()
            .filter(|item| *item != *expected)
            {
                assert!(!bodies[index].contains(other));
            }
        }
        assert!(!home.join("memory.db").exists());
        for project in &projects {
            let saved =
                ContextEngine::open_existing_at(&registry.database_path(&project.id).unwrap())
                    .unwrap()
                    .recent_exchanges()
                    .unwrap();
            assert_eq!(
                saved.len(),
                if project.id == projects[0].id { 3 } else { 2 }
            );
            assert_eq!(saved.last().unwrap().request, "What is the landmark?");
        }
    }

    #[test]
    fn provider_wait_keeps_project_switch_busy_until_the_reply_is_delivered() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(parent.join("dope-agent"));
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let project = registry.create_existing("A", &root).unwrap();
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let (received_tx, received_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let provider = thread::spawn(move || {
            let (mut wire, _) = model.accept().unwrap();
            wire.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(wire.try_clone().unwrap());
            let mut line = String::new();
            let mut length = 0;
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some((key, value)) = line.split_once(':')
                    && key.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            received_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let response = r#"{"choices":[{"message":{"content":"settled answer"}}]}"#;
            write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
        });
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        config.memory_path = parent.join("dope-agent/memory.db");
        let router = config.brains.clone();
        let server = RunningServer::with_config(Arc::new(config));
        router.select_project(&registry, &project.id).unwrap();
        let socket = server.socket.path.clone();
        let client = thread::spawn(move || {
            request_at(
                &Request::Ask {
                    prompt: "Hello".into(),
                },
                &socket,
            )
            .unwrap()
        });
        received_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            router.select_general().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        release_tx.send(()).unwrap();
        assert!(
            matches!(client.join().unwrap(), Response::Message { text } if text == "settled answer")
        );
        provider.join().unwrap();
        router.select_general().unwrap();
        assert_eq!(router.status().unwrap().0, BrainId::General);
    }

    fn wav_fixture() -> Vec<u8> {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&38_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&16_000_u32.to_le_bytes());
        wav.extend_from_slice(&32_000_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&2_u32.to_le_bytes());
        wav.extend_from_slice(&0_i16.to_le_bytes());
        wav
    }

    fn mock_voice(request_count: usize) -> (u16, Arc<AtomicUsize>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let observed = peak.clone();
        let handle = thread::spawn(move || {
            let mut workers = Vec::new();
            for _ in 0..request_count {
                let (mut wire, _) = listener.accept().unwrap();
                let active = active.clone();
                let peak = peak.clone();
                workers.push(thread::spawn(move || {
                    let mut reader = BufReader::new(wire.try_clone().unwrap());
                    let mut first = String::new();
                    reader.read_line(&mut first).unwrap();
                    let mut length = 0;
                    loop {
                        let mut line = String::new();
                        reader.read_line(&mut line).unwrap();
                        if line == "\r\n" { break; }
                        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                            length = value.trim().parse().unwrap();
                        }
                    }
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    let (kind, payload) = if first.contains("/api/transcribe") {
                        assert_eq!(body, wav_fixture());
                        ("application/json", br#"{"final":"fixture transcript"}"#.to_vec())
                    } else if first.contains("/api/tts") {
                        let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(now, Ordering::SeqCst);
                        thread::sleep(Duration::from_millis(80));
                        active.fetch_sub(1, Ordering::SeqCst);
                        ("application/json", br#"{}"#.to_vec())
                    } else {
                        assert!(first.contains("/api/generated.wav"), "{first}");
                        ("audio/wav", wav_fixture())
                    };
                    write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", payload.len()).unwrap();
                    wire.write_all(&payload).unwrap();
                }));
            }
            for worker in workers {
                worker.join().unwrap();
            }
        });
        (port, observed, handle)
    }

    fn mock_config(port: u16) -> Arc<AgentConfig> {
        let mut config = test_config();
        Arc::get_mut(&mut config).unwrap().voice =
            crate::voice::VoiceConfig::try_from(crate::voice::VoiceSettings {
                enabled: true,
                stt_provider: Some("voice-lab".into()),
                stt_model: Some("Moonshine English Small Streaming".into()),
                stt_device: Some("cpu".into()),
                stt_endpoint: Some(format!("http://127.0.0.1:{port}/api/transcribe")),
                tts_provider: Some("voice-lab".into()),
                tts_model: Some("english_18m_2026-10".into()),
                tts_device: Some("cpu".into()),
                tts_endpoint: Some(format!("http://127.0.0.1:{port}/api/tts")),
                tts_voice: Some("alba".into()),
                ..Default::default()
            })
            .unwrap();
        config
    }

    #[test]
    #[ignore = "run test binary from the pinned C4 package bin directory"]
    fn managed_pocket_private_ipc_concurrent_ids() {
        let mut config = test_config();
        Arc::get_mut(&mut config).unwrap().voice =
            crate::voice::VoiceConfig::try_from(crate::voice::VoiceSettings {
                enabled: true,
                stt_provider: Some("voice-lab".into()),
                stt_model: Some("Moonshine English Small Streaming".into()),
                stt_device: Some("cpu".into()),
                stt_endpoint: Some("http://127.0.0.1:8765/api/transcribe".into()),
                tts_provider: Some("pocket-native".into()),
                tts_model: Some("english_18m_2026-10".into()),
                tts_device: Some("cpu".into()),
                tts_voice: Some("anna".into()),
                tts_speed: Some(1.0),
                ..Default::default()
            })
            .unwrap();
        let server = RunningServer::with_config(config);
        match server.request(&Request::SpeechStatus) {
            Response::SpeechStatus { tts, .. } => {
                assert_eq!(tts.state, crate::protocol::SpeechRuntimePhase::Loading);
            }
            other => panic!("unexpected status: {other:?}"),
        }
        thread::scope(|scope| {
            let path = &server.socket.path;
            let first = scope.spawn(|| {
                crate::speech_ipc::synthesize_at(path, 601, 1, "Hello from Anna.").unwrap()
            });
            let second = scope.spawn(|| {
                crate::speech_ipc::synthesize_at(path, 602, 2, "A second ordered phrase.").unwrap()
            });
            for wav in [first.join().unwrap(), second.join().unwrap()] {
                let (encoding, channels, rate, bits, data) =
                    crate::voice::validate_wav(&wav, crate::voice::MAX_TTS_BYTES).unwrap();
                assert_eq!((encoding, channels, rate, bits), (1, 1, 24_000, 16));
                assert!(data > 0);
            }
        });
        thread::scope(|scope| {
            let path = &server.socket.path;
            let pending = scope.spawn(|| {
                crate::speech_ipc::synthesize_at(
                    path,
                    603,
                    1,
                    &"This is a private cancellation test. ".repeat(50),
                )
            });
            thread::sleep(Duration::from_millis(100));
            assert_eq!(
                server.request(&Request::SpeechCancel {
                    kind: crate::protocol::SpeechKind::Synthesis,
                    id: 603,
                }),
                Response::SpeechCancelled {
                    kind: crate::protocol::SpeechKind::Synthesis,
                    id: 603,
                }
            );
            assert!(
                pending
                    .join()
                    .unwrap()
                    .unwrap_err()
                    .to_string()
                    .contains("Speech request cancelled")
            );
        });
        let retry = crate::speech_ipc::synthesize_at(
            &server.socket.path,
            604,
            1,
            "The next private phrase is still available.",
        )
        .unwrap();
        assert!(crate::voice::validate_wav(&retry, crate::voice::MAX_TTS_BYTES).is_ok());
    }

    #[test]
    fn speech_binary_roundtrip_and_serial_synthesis() {
        let (port, peak, mock) = mock_voice(5);
        let server = RunningServer::with_config(mock_config(port));
        assert!(matches!(
            server.request(&Request::SpeechStatus),
            Response::SpeechStatus {
                configured: true,
                observed_reachable: None,
                observed_loaded: None,
                ..
            }
        ));
        assert_eq!(
            crate::speech_ipc::transcribe_at(&server.socket.path, 101, &wav_fixture()).unwrap(),
            "fixture transcript"
        );
        thread::scope(|scope| {
            let path = &server.socket.path;
            for id in [201, 202] {
                scope.spawn(move || {
                    assert_eq!(
                        crate::speech_ipc::synthesize_at(path, id, 1, "Hello").unwrap(),
                        wav_fixture()
                    );
                });
            }
        });
        mock.join().unwrap();
        assert_eq!(peak.load(Ordering::SeqCst), 1);
        assert_eq!(server.request(&Request::Ping), Response::Pong);
    }

    #[test]
    fn speech_rejects_bad_lengths_short_payload_and_cancelled_identity() {
        let server = RunningServer::new();
        let path = &server.socket.path;
        assert!(matches!(
            server.request(&Request::SpeechTranscribe {
                utterance_id: 1,
                wav_bytes: 960_045
            }),
            Response::SpeechError { .. }
        ));
        let mut wire = UnixStream::connect(path).unwrap();
        wire.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        wire.write_all(
            b"{\"command\":\"speech_transcribe\",\"utterance_id\":2,\"wav_bytes\":44}\nshort",
        )
        .unwrap();
        wire.shutdown(std::net::Shutdown::Write).unwrap();
        assert!(matches!(
            serde_json::from_slice::<Response>(&read_frame(&wire).unwrap()).unwrap(),
            Response::SpeechError { id: 2, .. }
        ));
        assert!(crate::speech_ipc::transcribe_at(path, 3, &[0; 44]).is_err());
        let mut wire = UnixStream::connect(path).unwrap();
        wire.write_all(
            b"{\"command\":\"speech_transcribe\",\"utterance_id\":6,\"wav_bytes\":44}\n",
        )
        .unwrap();
        wire.write_all(&[0; 44]).unwrap();
        assert!(matches!(
            serde_json::from_slice::<Response>(&read_frame(&wire).unwrap()).unwrap(),
            Response::SpeechError { id: 6, .. }
        ));
        let mut wire = UnixStream::connect(path).unwrap();
        wire.write_all(
            b"{\"command\":\"speech_transcribe\",\"utterance_id\":7,\"wav_bytes\":44}\n",
        )
        .unwrap();
        drop(wire);
        assert_eq!(server.request(&Request::Ping), Response::Pong);
        assert!(matches!(
            server.request(&Request::SpeechCancel {
                kind: SpeechKind::Transcription,
                id: 4
            }),
            Response::SpeechCancelled { id: 4, .. }
        ));
        let mut wire = UnixStream::connect(path).unwrap();
        wire.write_all(
            b"{\"command\":\"speech_transcribe\",\"utterance_id\":4,\"wav_bytes\":46}\n",
        )
        .unwrap();
        wire.write_all(&wav_fixture()).unwrap();
        assert!(matches!(
            serde_json::from_slice::<Response>(&read_frame(&wire).unwrap()).unwrap(),
            Response::SpeechError { id: 4, .. }
        ));
        assert!(matches!(
            server.request(&Request::SpeechCancel {
                kind: SpeechKind::Synthesis,
                id: 5
            }),
            Response::SpeechCancelled { id: 5, .. }
        ));
        assert!(
            crate::speech_ipc::synthesize_at(path, 5, 1, "Hello")
                .unwrap_err()
                .to_string()
                .contains("cancelled")
        );
    }

    #[test]
    fn speech_client_rejects_stale_reply_and_unsafe_socket_mode() {
        let socket = TestSocket::new();
        fs::write(socket.path.with_extension("lock"), "").unwrap();
        let listener = UnixListener::bind(&socket.path).unwrap();
        fs::set_permissions(&socket.path, fs::Permissions::from_mode(0o600)).unwrap();
        let path = socket.path.clone();
        let reply = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let _ = read_frame(&wire).unwrap();
            write_response(
                &mut wire,
                &Response::SpeechTranscript {
                    utterance_id: 99,
                    text: "stale".into(),
                },
            )
            .unwrap();
        });
        assert!(
            crate::speech_ipc::transcribe_at(&path, 98, &wav_fixture())
                .unwrap_err()
                .to_string()
                .contains("stale")
        );
        reply.join().unwrap();
        fs::set_permissions(&socket.path, fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(
            crate::speech_ipc::transcribe_at(&socket.path, 100, &wav_fixture())
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn speech_cancel_during_backend_suppresses_audio() {
        let (port, peak, mock) = mock_voice(2);
        let server = RunningServer::with_config(mock_config(port));
        let path = server.socket.path.clone();
        let pending =
            thread::spawn(move || crate::speech_ipc::synthesize_at(&path, 301, 1, "Hello"));
        let deadline = Instant::now() + Duration::from_secs(2);
        while peak.load(Ordering::SeqCst) == 0 {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert!(matches!(
            server.request(&Request::SpeechCancel {
                kind: SpeechKind::Synthesis,
                id: 301
            }),
            Response::SpeechCancelled { id: 301, .. }
        ));
        assert!(
            pending
                .join()
                .unwrap()
                .unwrap_err()
                .to_string()
                .contains("cancelled")
        );
        mock.join().unwrap();
    }

    #[test]
    fn formats_seconds() {
        assert_eq!(format_uptime(45), "45 seconds");
    }

    #[test]
    fn formats_minutes() {
        assert_eq!(format_uptime(431), "7 minutes, 11 seconds");
    }

    #[test]
    fn formats_hours() {
        assert_eq!(format_uptime(3661), "1 hour, 1 minute, 1 second");
    }

    #[test]
    fn formats_zero() {
        assert_eq!(format_uptime(0), "0 seconds");
    }

    #[test]
    fn ping_and_uptime() {
        let server = RunningServer::new();
        assert_eq!(server.request(&Request::Ping), Response::Pong);
        assert!(
            matches!(server.request(&Request::Uptime), Response::Uptime { formatted, .. } if formatted.ends_with("seconds"))
        );
    }

    #[test]
    fn observation_ipc_requires_same_user_and_fresh_confirmed_grant() {
        use crate::protocol::{
            ObservationAction, ObservationPhase, ObservationScope, StoragePhase,
        };

        let server = RunningServer::new();
        let Response::ObservationStatus { status: initial } =
            server.request(&Request::ObservationStatus)
        else {
            panic!("missing status")
        };
        assert_eq!(initial.phase, ObservationPhase::Off);
        assert!(!initial.interpretation_storage_enabled);
        let grant = Request::ObservationChange {
            expected_epoch: initial.epoch,
            action: ObservationAction::Grant {
                scope: ObservationScope::Window { id: 42 },
                excluded_apps: vec!["secret.app".into()],
                seconds: 60,
            },
        };
        assert!(matches!(server.request(&grant), Response::Error { .. }));
        let armed = request_at_with_approval(&grant, &server.socket.path, &mut |_, summary| {
            assert!(summary.contains("Window { id: 42 }"));
            assert!(summary.contains("60 seconds"));
            assert!(summary.contains("secret.app"));
            Ok(true)
        })
        .unwrap();
        let Response::ObservationStatus { status: armed } = armed else {
            panic!("missing grant status")
        };
        assert_eq!(armed.phase, ObservationPhase::Armed);
        assert_eq!(armed.scope, Some(ObservationScope::Window { id: 42 }));
        assert_eq!(armed.excluded_apps, ["secret.app"]);
        assert!(matches!(
            request_at_with_approval(&grant, &server.socket.path, &mut |_, _| Ok(true)).unwrap(),
            Response::Error { .. }
        ));

        let store_grant = Request::ObservationChange {
            expected_epoch: armed.epoch,
            action: ObservationAction::StoreGrant {
                scope: ObservationScope::Window { id: 42 },
                seconds: 30,
            },
        };
        assert!(matches!(
            server.request(&store_grant),
            Response::Error { .. }
        ));
        let confirmed_storage =
            request_at_with_approval(&store_grant, &server.socket.path, &mut |_, summary| {
                assert!(summary.contains("Separately allow"));
                assert!(summary.contains("Existing records require Forget"));
                Ok(true)
            })
            .unwrap();
        let Response::ObservationStatus { status: stored } = confirmed_storage else {
            panic!("missing storage status")
        };
        assert_eq!(stored.storage_phase, StoragePhase::Armed);
        assert!(stored.interpretation_storage_enabled);
        assert!(stored.storage_grant_id.is_some());
        assert!(matches!(
            server.request(&store_grant),
            Response::Error { .. }
        ));
        let store_pause = server.request(&Request::ObservationChange {
            expected_epoch: stored.epoch,
            action: ObservationAction::StorePause,
        });
        let Response::ObservationStatus {
            status: store_paused,
        } = store_pause
        else {
            panic!("missing paused storage status")
        };
        assert_eq!(store_paused.storage_phase, StoragePhase::Paused);
        assert!(!store_paused.interpretation_storage_enabled);
        let store_revoke = server.request(&Request::ObservationChange {
            expected_epoch: store_paused.epoch,
            action: ObservationAction::StoreRevoke,
        });
        let Response::ObservationStatus { status: store_off } = store_revoke else {
            panic!("missing revoked storage status")
        };
        assert_eq!(store_off.storage_phase, StoragePhase::Off);

        let pause = server.request(&Request::ObservationChange {
            expected_epoch: store_off.epoch,
            action: ObservationAction::Pause,
        });
        let Response::ObservationStatus { status: paused } = pause else {
            panic!("missing pause status")
        };
        assert_eq!(paused.phase, ObservationPhase::Paused);
        let revoked = server.request(&Request::ObservationChange {
            expected_epoch: paused.epoch,
            action: ObservationAction::Revoke,
        });
        assert!(
            matches!(revoked, Response::ObservationStatus { status } if status.phase == ObservationPhase::Off && status.scope.is_none())
        );

        let stream = UnixStream::connect(&server.socket.path).unwrap();
        let uid = unsafe { libc::geteuid() };
        assert!(super::same_user_peer(&stream, uid));
        assert!(!super::same_user_peer(&stream, uid.wrapping_add(1)));
    }

    #[test]
    fn observation_status_reopens_off_and_rejects_excessive_scope_input() {
        use crate::protocol::{ObservationAction, ObservationPhase, ObservationScope};
        let server = RunningServer::new();
        let Response::ObservationStatus { status } = server.request(&Request::ObservationStatus)
        else {
            panic!("missing status")
        };
        let excessive = Request::ObservationChange {
            expected_epoch: status.epoch,
            action: ObservationAction::Grant {
                scope: ObservationScope::Window { id: 10 },
                excluded_apps: vec!["app".into(); 17],
                seconds: 60,
            },
        };
        assert!(matches!(
            request_at_with_approval(&excessive, &server.socket.path, &mut |_, _| Ok(true))
                .unwrap(),
            Response::Error { .. }
        ));
        let Response::ObservationStatus { status: after } =
            server.request(&Request::ObservationStatus)
        else {
            panic!("missing status")
        };
        assert_eq!(after.phase, ObservationPhase::Off);
        assert_eq!(after.epoch, status.epoch);
        drop(server);
        let restarted = RunningServer::new();
        assert!(
            matches!(restarted.request(&Request::ObservationStatus), Response::ObservationStatus { status } if status.phase == ObservationPhase::Off && status.scope.is_none())
        );
    }

    #[test]
    fn buffered_grounded_answer_is_not_emitted_after_final_revoke_or_correction() {
        use super::finish_grounded_answer;
        use crate::protocol::{ObservationAction, ObservationScope};
        let config = test_config();
        let server = RunningServer::with_config(Arc::clone(&config));
        let scope = ObservationScope::Window { id: 42 };
        let initial = config.observation.lock().unwrap().status().unwrap();
        let grant = Request::ObservationChange {
            expected_epoch: initial.epoch,
            action: ObservationAction::Grant {
                scope: scope.clone(),
                excluded_apps: Vec::new(),
                seconds: 60,
            },
        };
        let Response::ObservationStatus { status: armed } =
            request_at_with_approval(&grant, &server.socket.path, &mut |_, _| Ok(true)).unwrap()
        else {
            panic!("fixture grant failed");
        };
        let source = config
            .engine
            .lock()
            .unwrap()
            .commit_exchange("fixture source", "reply", false)
            .unwrap();
        let authority_epoch = config.engine.lock().unwrap().authority_epoch();
        let buffered = |policy_epoch| crate::inference::GroundedAnswer {
            text: "BUFFERED_SCREEN_MARKER".into(),
            captured: true,
            screen_derived: false,
            selected_derived: Vec::new(),
            authority_epoch: Some(authority_epoch),
            policy_epoch: Some(policy_epoch),
        };

        // Simulate the gap after a provider has returned but before IPC writes
        // its first answer event. A completed revoke must win that boundary.
        assert!(matches!(
            server.request(&Request::ObservationChange {
                expected_epoch: armed.epoch,
                action: ObservationAction::Revoke,
            }),
            Response::ObservationStatus { .. }
        ));
        let (mut sender, receiver) = UnixStream::pair().unwrap();
        finish_grounded_answer(
            &mut sender,
            &config,
            97_301,
            &Cell::new(0),
            buffered(armed.epoch),
            Some(&scope),
            || Ok(()),
        )
        .unwrap();
        drop(sender);
        let first: Response = serde_json::from_slice(&read_frame(&receiver).unwrap()).unwrap();
        assert!(matches!(
            first,
            Response::Stream {
                event: StreamEvent::Error { .. },
                ..
            }
        ));
        assert!(read_frame(&receiver).unwrap().is_empty());

        // A fresh grant cannot release an answer based on an earlier source
        // revision after the owner has corrected it.
        let current = config.observation.lock().unwrap().status().unwrap();
        let fresh = Request::ObservationChange {
            expected_epoch: current.epoch,
            action: ObservationAction::Grant {
                scope: scope.clone(),
                excluded_apps: Vec::new(),
                seconds: 60,
            },
        };
        let Response::ObservationStatus { status: armed } =
            request_at_with_approval(&fresh, &server.socket.path, &mut |_, _| Ok(true)).unwrap()
        else {
            panic!("fresh fixture grant failed");
        };
        assert!(matches!(
            server.request(&Request::MemoryCorrect {
                source_id: source,
                expected_revision: 1,
                claim: "corrected fixture source".into(),
            }),
            Response::MemoryCorrected { .. }
        ));
        let (mut sender, receiver) = UnixStream::pair().unwrap();
        finish_grounded_answer(
            &mut sender,
            &config,
            97_302,
            &Cell::new(0),
            buffered(armed.epoch),
            Some(&scope),
            || Ok(()),
        )
        .unwrap();
        drop(sender);
        let first: Response = serde_json::from_slice(&read_frame(&receiver).unwrap()).unwrap();
        assert!(matches!(
            first,
            Response::Stream {
                event: StreamEvent::Error { .. },
                ..
            }
        ));
        assert!(read_frame(&receiver).unwrap().is_empty());
    }

    #[test]
    fn memory_ipc_lists_previews_and_requires_approval_before_delete() {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut store = ContextEngine::open_at(&path).unwrap();
        store
            .commit_exchange("saved prompt", "saved final", false)
            .unwrap();
        let mut config = test_config();
        Arc::get_mut(&mut config).unwrap().engine =
            std::sync::Arc::new(std::sync::Mutex::new(store));
        let server = RunningServer::with_config(config);
        assert!(matches!(
            server.request(&Request::MemoryList { before_id: None }),
            Response::MemoryPage { entries, next_before_id: None }
                if entries.len() == 1 && entries[0].id == 1 && entries[0].user_preview == "saved prompt"
        ));
        assert!(matches!(
            server.request(&Request::MemoryDelete { id: 1 }),
            Response::Error { message } if message.contains("cancelled")
        ));
        assert!(matches!(
            raw_request(
                &server.socket.path,
                b"{\"command\":\"memory_delete\",\"id\":\"bad\"}\n"
            ),
            Response::Error { .. }
        ));
        let deleted = request_at_with_approval(
            &Request::MemoryDelete { id: 1 },
            &server.socket.path,
            &mut |_, summary| {
                assert_eq!(summary, "Forget context document #1");
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(deleted, Response::MemoryDeleted { id: 1 });
        assert!(matches!(
            server.request(&Request::MemoryList { before_id: None }),
            Response::MemoryPage { entries, .. } if entries.is_empty()
        ));
        assert!(matches!(
            request_at_with_approval(&Request::MemoryDelete { id: 1 }, &server.socket.path, &mut |_, _| Ok(true)).unwrap(),
            Response::Error { message } if message.contains("not found")
        ));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(
            server.request(&Request::MemoryList { before_id: None }),
            Response::Error { message } if message.contains("private regular file")
        ));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        drop(server);
        fs::write(&path, "invalid SQLite bytes").unwrap();
        assert!(ContextEngine::open_existing_at(&path).is_err());
    }

    #[test]
    fn memory_ipc_correction_search_and_forget_preserve_provenance() {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut store = ContextEngine::open_at(&path).unwrap();
        let source = store
            .commit_exchange("the lighthouse is amber", "old answer", false)
            .unwrap();
        let mut config = test_config();
        Arc::get_mut(&mut config).unwrap().engine =
            std::sync::Arc::new(std::sync::Mutex::new(store));
        let server = RunningServer::with_config(config);
        assert!(matches!(
            server.request(&Request::MemoryCorrect {
                source_id: source,
                expected_revision: 2,
                claim: "the lighthouse is blue".into(),
            }),
            Response::Error { .. }
        ));
        let corrected = server.request(&Request::MemoryCorrect {
            source_id: source,
            expected_revision: 1,
            claim: "the lighthouse is blue".into(),
        });
        let Response::MemoryCorrected { id, revision, .. } = corrected else {
            panic!("correction did not succeed: {corrected:?}");
        };
        assert_eq!(revision, 2);
        assert!(matches!(
            server.request(&Request::MemorySearch { query: "amber".into() }),
            Response::MemoryPage { entries, .. } if entries.is_empty()
        ));
        let Response::MemoryPage { entries, .. } = server.request(&Request::MemorySearch {
            query: "blue".into(),
        }) else {
            panic!("search failed");
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (
                entries[0].id,
                entries[0].source_id,
                entries[0].revision,
                entries[0].source.as_str(),
                entries[0].lifecycle.as_str()
            ),
            (id, Some(source), 2, "user_correction", "active")
        );
        assert!(matches!(
            server.request(&Request::MemoryDelete { id: source }),
            Response::Error { .. }
        ));
        assert!(matches!(
            server.request(&Request::MemorySearch { query: "blue".into() }),
            Response::MemoryPage { entries, .. } if entries.len() == 1
        ));
        assert_eq!(
            request_at_with_approval(
                &Request::MemoryDelete { id: source },
                &server.socket.path,
                &mut |_, _| Ok(true),
            )
            .unwrap(),
            Response::MemoryDeleted { id: source }
        );
        assert!(matches!(
            server.request(&Request::MemorySearch { query: "blue".into() }),
            Response::MemoryPage { entries, .. } if entries.is_empty()
        ));
        drop(server);
        assert!(
            ContextEngine::open_at(&path)
                .unwrap()
                .search_recall("blue", true)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn memory_inspection_page_fits_the_ipc_frame() {
        let mut store = ContextEngine::transient().unwrap();
        let text = "\\\"".repeat(40);
        for _ in 0..12 {
            store.commit_exchange(&text, &text, false).unwrap();
        }
        let mut config = test_config();
        Arc::get_mut(&mut config).unwrap().engine =
            std::sync::Arc::new(std::sync::Mutex::new(store));
        let server = RunningServer::with_config(config);
        let page = server.request(&Request::MemoryList { before_id: None });
        let Response::MemoryPage {
            entries,
            next_before_id,
        } = &page
        else {
            panic!("inspection did not return a page: {page:?}");
        };
        assert!(!entries.is_empty() && entries.len() <= 10);
        assert!(next_before_id.is_some());
        assert!(serde_json::to_vec(&page).unwrap().len() <= MAX_FRAME_BYTES);
        let continuation = server.request(&Request::MemoryList {
            before_id: *next_before_id,
        });
        let Response::MemoryPage { entries: later, .. } = continuation else {
            panic!("inspection continuation was unavailable");
        };
        assert!(!later.is_empty());
        assert!(later[0].id < entries.last().unwrap().id);
        assert!(
            entries
                .iter()
                .all(|entry| entry.user_preview.len() <= 48 && entry.answer_preview.len() <= 48)
        );
    }

    #[test]
    fn active_clear_and_dormant_delete_are_separate_approved_targets() {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut config = test_config();
        let settings = Arc::get_mut(&mut config).unwrap();
        settings.memory_path = path.clone();
        settings
            .engine
            .lock()
            .unwrap()
            .commit_exchange("active turn", "reply", false)
            .unwrap();
        let server = RunningServer::with_config(config);
        assert!(matches!(
            server.request(&Request::MemoryDormantList { before_id: None }),
            Response::Error { .. }
        ));
        assert!(!path.exists());
        let mut dormant = ContextEngine::open_at(&path).unwrap();
        dormant
            .commit_exchange("dormant turn", "reply", false)
            .unwrap();
        drop(dormant);
        assert!(matches!(
            server.request(&Request::MemoryDormantList { before_id: None }),
            Response::MemoryPage { entries, .. } if entries.len() == 1 && entries[0].user_preview == "dormant turn"
        ));
        assert!(matches!(
            server.request(&Request::MemoryClear),
            Response::Error { message } if message.contains("cancelled")
        ));
        assert!(matches!(
            server.request(&Request::MemoryList { before_id: None }),
            Response::MemoryPage { entries, .. } if entries.len() == 1
        ));
        let cleared = request_at_with_approval(&Request::MemoryClear, &server.socket.path, &mut |_, summary| {
            assert_eq!(summary, "Clear active working context; stored documents remain available for explicit topic recall");
            Ok(true)
        }).unwrap();
        assert_eq!(cleared, Response::MemoryCleared);
        assert!(matches!(
            server.request(&Request::MemoryList { before_id: None }),
            Response::MemoryPage { entries, .. } if entries.len() == 1
        ));
        assert!(matches!(
            server.request(&Request::MemoryDormantList { before_id: None }),
            Response::MemoryPage { entries, .. } if entries.len() == 1
        ));
        assert!(matches!(
            server.request(&Request::MemoryDeleteAll { target: crate::protocol::MemoryTarget::Dormant }),
            Response::Error { message } if message.contains("cancelled")
        ));
        let deleted = request_at_with_approval(
            &Request::MemoryDeleteAll {
                target: crate::protocol::MemoryTarget::Dormant,
            },
            &server.socket.path,
            &mut |_, summary| {
                assert_eq!(
                    summary,
                    "Delete all dormant memory.db documents and indexes"
                );
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(
            deleted,
            Response::MemoryAllDeleted {
                target: crate::protocol::MemoryTarget::Dormant
            }
        );
        assert!(matches!(
            server.request(&Request::MemoryDormantList { before_id: None }),
            Response::MemoryPage { entries, .. } if entries.is_empty()
        ));
        assert!(matches!(
            server.request(&Request::MemoryList { before_id: None }),
            Response::MemoryPage { entries, .. } if entries.len() == 1
        ));
    }

    #[test]
    fn private_ipc_text_and_stream_use_isolated_context() {
        let server = RunningServer::with_config(test_config());
        let question = "Can you open files?";
        assert!(matches!(server.request(&Request::PrivateAsk {
            prompt: question.into(), read_path: None, write_path: None,
        }), Response::Message { text } if text.contains("No read file is selected")));
        let streamed = request_stream_at_with_approval(
            &Request::PrivateAskStream {
                turn_id: 97_001,
                prompt: question.into(),
                read_path: None,
                write_path: None,
            },
            &server.socket.path,
            &mut |_, _| panic!("No action requested"),
            &mut |_| Ok(()),
        )
        .unwrap();
        assert!(
            matches!(streamed, Response::Message { text } if text.contains("No read file is selected"))
        );
        assert!(
            matches!(server.request(&Request::MemoryList { before_id: None }),
            Response::MemoryPage { entries, .. } if entries.is_empty())
        );
    }

    #[test]
    fn private_chat_reuses_only_ram_history_until_close() {
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            let mut bodies = Vec::new();
            for _ in 0..4 {
                let (mut wire, _) = model.accept().unwrap();
                bodies.push(mock_model_request(&mut wire).to_string());
                mock_model_response(
                    &mut wire,
                    serde_json::json!({
                        "choices":[{"message":{"content":"private fixture answer"}}]
                    }),
                );
            }
            bodies
        });
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        let durable = Arc::new(std::sync::Mutex::new(
            ContextEngine::open_at(&path).unwrap(),
        ));
        config.brains.set_general(Arc::clone(&durable)).unwrap();
        config.engine = Arc::clone(&durable);
        config.memory_enabled = true;
        let server = RunningServer::with_config(Arc::new(config));
        let private = |prompt: &str| Request::PrivateAsk {
            prompt: prompt.into(),
            read_path: None,
            write_path: None,
        };
        assert!(matches!(
            server.request(&private("lighthouse SECRET_PRIVATE_FIRST")),
            Response::Message { .. }
        ));
        assert!(matches!(
            server.request(&Request::ChatStatus),
            Response::ChatStatus {
                private_active: true,
                ..
            }
        ));
        assert!(matches!(
            server.request(&private("lighthouse private followup")),
            Response::Message { .. }
        ));
        let (epoch, chat) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch, chat, ..
            } => (brain_epoch, chat.id),
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&Request::ScopedAsk {
                brain: BrainId::General,
                epoch,
                chat: None,
                turn_key: Some("e".repeat(32)),
                references: Vec::new(),
                prompt: "lighthouse normal turn".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
                private: false,
            }),
            Response::Message { .. }
        ));
        assert!(matches!(
            server.request(&Request::PrivateChatClose),
            Response::Message { .. }
        ));
        assert!(matches!(
            server.request(&Request::ChatStatus),
            Response::ChatStatus {
                private_active: false,
                ..
            }
        ));
        assert!(matches!(
            server.request(&private("lighthouse private after close")),
            Response::Message { .. }
        ));
        let bodies = provider.join().unwrap();
        assert!(bodies[1].contains("SECRET_PRIVATE_FIRST"));
        assert!(!bodies[2].contains("SECRET_PRIVATE_FIRST"));
        assert!(!bodies[3].contains("SECRET_PRIVATE_FIRST"));
        assert!(
            matches!(server.request(&Request::MemoryList { before_id: None }),
            Response::MemoryPage { entries, .. } if entries.len() == 1)
        );
        drop(server);
        drop(durable);
        let reopened = ContextEngine::open_at(&path).unwrap();
        assert_eq!(reopened.list_chats().unwrap()[0].id, chat);
        assert_eq!(reopened.recent_exchanges().unwrap().len(), 1);
        let inspect = rusqlite::Connection::open(&path).unwrap();
        assert_eq!(inspect.query_row(
            "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'SECRET_PRIVATE_FIRST'", [],
            |row| row.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn chat_owner_ipc_lists_and_mutates_only_the_selected_brain() {
        let config = test_config();
        let engine = Arc::clone(&config.engine);
        let server = RunningServer::with_config(config);
        let (brain_epoch, first, first_epoch) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch,
                chat,
                chat_epoch,
                ..
            } => (brain_epoch, chat.id, chat_epoch),
            other => panic!("{other:?}"),
        };
        let turn = engine
            .lock()
            .unwrap()
            .commit_exchange("saffron owner search", "reply", false)
            .unwrap();
        let page = server.request(&Request::ChatList {
            brain: BrainId::General,
            epoch: brain_epoch,
            after_id: None,
            query: Some("saffron".into()),
        });
        assert!(
            matches!(page, Response::ChatPage { entries, .. } if entries.len() == 1 && entries[0].id == first)
        );
        assert!(matches!(server.request(&Request::ChatTurns {
            brain: BrainId::General, epoch: brain_epoch, chat_id: first.clone(), before_id: None,
        }), Response::ChatTurnPage { entries, .. } if entries.len() == 1 && entries[0].exchange_id == turn));
        let renamed = server.request(&Request::ChatRename {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: first.clone(),
            expected_chat_epoch: first_epoch,
            title: "Owner title".into(),
        });
        let renamed_epoch = match renamed {
            Response::ChatStatus {
                chat, chat_epoch, ..
            } => {
                assert_eq!(chat.title, "Owner title");
                chat_epoch
            }
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&Request::ChatSavedMemory {
                brain: BrainId::General,
                epoch: brain_epoch,
                chat_id: first.clone(),
                expected_chat_epoch: first_epoch,
                enabled: false,
            }),
            Response::Error { .. }
        ));
        let memory_epoch = match server.request(&Request::ChatSavedMemory {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: first.clone(),
            expected_chat_epoch: renamed_epoch,
            enabled: false,
        }) {
            Response::ChatStatus {
                chat, chat_epoch, ..
            } => {
                assert!(!chat.use_saved_memory);
                chat_epoch
            }
            other => panic!("{other:?}"),
        };
        let archive_epoch = match server.request(&Request::ChatArchive {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: first.clone(),
            expected_chat_epoch: memory_epoch,
            archived: true,
        }) {
            Response::ChatStatus {
                chat, chat_epoch, ..
            } => {
                assert!(chat.archived);
                chat_epoch
            }
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            server.request(&Request::ChatClear {
                brain: BrainId::Project("wrong".into()),
                epoch: brain_epoch,
                chat_id: first.clone(),
                expected_chat_epoch: archive_epoch,
            }),
            Response::Error { .. }
        ));
        assert!(matches!(
            server.request(&Request::ChatClear {
                brain: BrainId::General,
                epoch: brain_epoch,
                chat_id: first.clone(),
                expected_chat_epoch: archive_epoch,
            }),
            Response::ChatStatus { .. }
        ));
        assert!(
            engine
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()
                .is_empty()
        );
        assert!(engine.lock().unwrap().inspect_document(turn).is_ok());
    }

    #[test]
    fn transcript_chunks_preserve_full_turn_and_recheck_brain_and_revision() {
        let config = test_config();
        let engine = Arc::clone(&config.engine);
        let server = RunningServer::with_config(config);
        let (epoch, chat_id) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch, chat, ..
            } => (brain_epoch, chat.id),
            other => panic!("{other:?}"),
        };
        let user = "Question 🌿 ".repeat(70);
        let answer = "Answer \"quoted\" \\ newline\n".repeat(45);
        let turn_id = engine
            .lock()
            .unwrap()
            .commit_exchange(&user, &answer, false)
            .unwrap();
        let mut offset = 0;
        let mut joined = String::new();
        loop {
            let response = server.request(&Request::ChatTurnText {
                brain: BrainId::General,
                epoch,
                chat_id: chat_id.clone(),
                exchange_id: turn_id,
                revision: 1,
                offset,
            });
            assert!(serde_json::to_vec(&response).unwrap().len() < MAX_FRAME_BYTES);
            let Response::ChatTurnTextChunk {
                brain,
                brain_epoch,
                chat_id: returned_chat,
                exchange_id,
                revision,
                offset: returned_offset,
                user_bytes,
                text,
                next_offset,
            } = response
            else {
                panic!("Expected transcript chunk")
            };
            assert_eq!(
                (brain, brain_epoch, returned_chat, exchange_id, revision),
                (BrainId::General, epoch, chat_id.clone(), turn_id, 1)
            );
            assert_eq!(returned_offset, offset);
            assert_eq!(user_bytes, user.len());
            joined.push_str(&text);
            match next_offset {
                Some(next) => {
                    assert_eq!(next, joined.len());
                    offset = next;
                }
                None => break,
            }
        }
        assert_eq!(joined, user + &answer);
        for request in [
            Request::ChatTurnText {
                brain: BrainId::Project("other".into()),
                epoch,
                chat_id: chat_id.clone(),
                exchange_id: turn_id,
                revision: 1,
                offset: 0,
            },
            Request::ChatTurnText {
                brain: BrainId::General,
                epoch,
                chat_id: chat_id.clone(),
                exchange_id: turn_id,
                revision: 2,
                offset: 0,
            },
            Request::ChatTurnText {
                brain: BrainId::General,
                epoch,
                chat_id: chat_id.clone(),
                exchange_id: turn_id,
                revision: 1,
                offset: 10,
            },
        ] {
            assert!(matches!(server.request(&request), Response::Error { .. }));
        }
    }

    #[test]
    fn full_transcript_returns_answer_marked_not_saved_without_pruning() {
        let model = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/chat/completions", model.local_addr().unwrap());
        let provider = thread::spawn(move || {
            let (mut wire, _) = model.accept().unwrap();
            assert!(
                mock_model_request(&mut wire)
                    .to_string()
                    .contains("capacity test")
            );
            mock_model_response(
                &mut wire,
                serde_json::json!({
                    "choices":[{"message":{"content":"CAPACITY_ANSWER"}}]
                }),
            );
        });
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("memory.db");
        let mut config = Arc::try_unwrap(test_config()).ok().unwrap();
        config.endpoint = endpoint;
        config.brains.configure_transcript_turn_limit(10).unwrap();
        let durable = Arc::new(std::sync::Mutex::new(
            ContextEngine::open_at(&path).unwrap(),
        ));
        config.brains.set_general(Arc::clone(&durable)).unwrap();
        config.engine = Arc::clone(&durable);
        config.memory_enabled = true;
        let (first, second) = {
            let mut engine = durable.lock().unwrap();
            let (first, epoch) = engine.active_chat().unwrap();
            for index in 0..5 {
                engine
                    .commit_exchange(&format!("first {index}"), "answer", false)
                    .unwrap();
            }
            let second = engine.create_chat("Second").unwrap();
            engine.select_chat(&second.id, epoch).unwrap();
            for index in 0..5 {
                engine
                    .commit_exchange(&format!("second {index}"), "answer", false)
                    .unwrap();
            }
            (first.id, second.id)
        };
        let server = RunningServer::with_config(Arc::new(config));
        let (brain_epoch, chat_epoch) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch,
                chat,
                chat_epoch,
                usage,
                ..
            } => {
                assert_eq!(chat.id, second);
                assert_eq!((usage.retained_turns, usage.turn_limit), (10, 10));
                (brain_epoch, chat_epoch)
            }
            other => panic!("{other:?}"),
        };
        let response = server.request(&Request::ScopedAsk {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat: Some(crate::protocol::ChatRef {
                id: second.clone(),
                epoch: chat_epoch,
            }),
            turn_key: Some("f".repeat(32)),
            references: Vec::new(),
            prompt: "capacity test".into(),
            read_path: None,
            write_path: None,
            model: None,
            image_path: None,
            private: false,
        });
        assert!(
            matches!(&response, Response::Message { text } if text.contains("CAPACITY_ANSWER") && text.contains("Not saved to this chat")),
            "{response:?}"
        );
        provider.join().unwrap();
        assert!(
            matches!(server.request(&Request::ChatStatus), Response::ChatStatus {
            chat, usage, ..
        } if chat.completeness == "incomplete" && usage.active_chat_unsaved_gaps == 1 && usage.retained_turns == 10)
        );
        assert!(
            durable
                .lock()
                .unwrap()
                .committed_turn(&"f".repeat(32))
                .unwrap()
                .is_none()
        );
        drop(server);
        drop(durable);
        let reopened = ContextEngine::open_at(&path).unwrap();
        assert_eq!(reopened.list_chats().unwrap().len(), 2);
        assert!(reopened.inspect_chat(&first).unwrap().is_some());
        assert_eq!(reopened.active_chat().unwrap().0.completeness, "incomplete");
        assert_eq!(reopened.recent_exchanges().unwrap().len(), 5);
        let inspect = rusqlite::Connection::open(&path).unwrap();
        assert_eq!(
            inspect
                .query_row(
                    "SELECT count(*) FROM document_fts WHERE document_fts MATCH 'capacity'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }

    #[test]
    fn chat_delete_requires_exact_confirmation_and_cannot_reuse_stale_epoch() {
        let config = test_config();
        let engine = Arc::clone(&config.engine);
        let server = RunningServer::with_config(config);
        let (brain_epoch, first, epoch) = match server.request(&Request::ChatStatus) {
            Response::ChatStatus {
                brain_epoch,
                chat,
                chat_epoch,
                ..
            } => (brain_epoch, chat.id, chat_epoch),
            other => panic!("{other:?}"),
        };
        let source = engine
            .lock()
            .unwrap()
            .commit_exchange("delete marker", "answer", false)
            .unwrap();
        let second = match server.request(&Request::ChatCreate {
            brain: BrainId::General,
            epoch: brain_epoch,
            title: "Keep".into(),
        }) {
            Response::ChatCreated { chat, .. } => chat.id,
            other => panic!("{other:?}"),
        };
        let delete = |confirmation: &str| Request::ChatDelete {
            brain: BrainId::General,
            epoch: brain_epoch,
            chat_id: first.clone(),
            expected_chat_epoch: epoch,
            confirm_id: confirmation.into(),
        };
        assert!(matches!(
            server.request(&delete("wrong")),
            Response::Error { .. }
        ));
        assert_eq!(engine.lock().unwrap().active_chat().unwrap().0.id, first);
        assert!(
            matches!(server.request(&delete(&first)), Response::ChatStatus { chat, .. }
            if chat.id == second)
        );
        assert!(engine.lock().unwrap().inspect_document(source).is_err());
        assert!(matches!(
            server.request(&delete(&first)),
            Response::Error { .. }
        ));
        assert_eq!(server.request(&Request::Ping), Response::Pong);
    }

    #[test]
    fn malformed_and_oversized_requests_get_errors() {
        let server = RunningServer::new();
        for bytes in [
            b"{bad json}\n".as_slice(),
            b"\xff\n",
            b"partial",
            b"{\"command\":\"echo\",\"text\":\"old\"}\n",
            b"{\"command\":\"stats\"}\n",
        ] {
            assert!(matches!(
                raw_request(&server.socket.path, bytes),
                Response::Error { .. }
            ));
        }
        let oversized = vec![b'x'; MAX_FRAME_BYTES + 1];
        assert!(matches!(
            raw_request(&server.socket.path, &oversized),
            Response::Error { .. }
        ));
        assert!(
            request_at(
                &Request::Ask {
                    prompt: "x".repeat(MAX_FRAME_BYTES),
                },
                &server.socket.path
            )
            .is_err()
        );
    }

    #[test]
    fn concurrent_clients_and_worker_limit() {
        let server = RunningServer::new();
        thread::scope(|scope| {
            for _ in 0..MAX_WORKERS {
                scope.spawn(|| assert_eq!(server.request(&Request::Ping), Response::Pong));
            }
        });
        let idle: Vec<_> = (0..MAX_WORKERS)
            .map(|_| UnixStream::connect(&server.socket.path).unwrap())
            .collect();
        let deadline = Instant::now() + Duration::from_secs(2);
        while server.request(&Request::Ping)
            != (Response::Error {
                message: "Agent busy".into(),
            })
        {
            assert!(Instant::now() < deadline, "workers did not reach limit");
            thread::sleep(Duration::from_millis(2));
        }
        drop(idle);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if server.request(&Request::Ping) == Response::Pong {
                break;
            }
            assert!(Instant::now() < deadline, "workers were not released");
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn stale_socket_recovery_and_active_socket_protection() {
        let socket = TestSocket::new();
        drop(UnixListener::bind(&socket.path).unwrap());
        let server = IpcServer::bind_at(socket.path.clone(), test_config()).unwrap();
        assert!(IpcServer::bind_at(socket.path.clone(), test_config()).is_err());
        drop(server);
        assert!(!socket.path.exists());
    }

    #[test]
    fn shutdown_waits_for_worker_and_preserves_replaced_socket() {
        let socket = TestSocket::new();
        let mut server = IpcServer::bind_at(socket.path.clone(), test_config()).unwrap();
        let idle = UnixStream::connect(&socket.path).unwrap();
        server.poll(Instant::now()).unwrap();
        fs::remove_file(&socket.path).unwrap();
        let replacement = UnixListener::bind(&socket.path).unwrap();
        drop(idle);
        drop(server);
        assert!(socket.path.exists());
        drop(replacement);
    }

    #[test]
    fn approval_denial_mismatch_expiry_and_disconnect_fail_closed() {
        use crate::protocol::Decision;
        for case in 0..4 {
            let (mut server, mut client) = UnixStream::pair().unwrap();
            let worker = thread::spawn(move || {
                approval_for(&mut server, "Open exact URL", Duration::from_millis(80))
            });
            let frame = read_frame(&client).unwrap();
            let pending: Response = serde_json::from_slice(&frame).unwrap();
            let Response::Approval { id, summary } = pending else {
                panic!("Expected approval");
            };
            assert_eq!(summary, "Open exact URL");
            if case == 3 {
                drop(client);
            } else if case != 2 {
                let decision = Decision {
                    id: if case == 1 {
                        "replayed-old-id".into()
                    } else {
                        id
                    },
                    approve: case == 1,
                };
                client
                    .write_all(serde_json::to_string(&decision).unwrap().as_bytes())
                    .unwrap();
                client.write_all(b"\n").unwrap();
            }
            let result = worker.join().unwrap();
            match case {
                0 => assert!(!result.unwrap()),
                1 => assert_eq!(
                    result.unwrap_err().kind(),
                    std::io::ErrorKind::PermissionDenied
                ),
                _ => assert!(result.is_err()),
            }
        }
    }
}
