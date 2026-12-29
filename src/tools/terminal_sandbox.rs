//! Internal, read-only diagnostic runner. Task 08 owns any user-visible activation.
//!
//! Bubblewrap pins a preopened workspace directory by file descriptor, then starts
//! a PID-namespace init/reaper. Killing that init destroys the whole namespace,
//! including children that leave the command's process group. No host HOME, run
//! directory, network, or caller environment is mounted into the sandbox.

use std::ffi::CStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const BWRAP: &str = "/usr/bin/bwrap";
const MAX_OUTPUT: usize = 64 * 1024;
const MAX_DURATION: Duration = Duration::from_secs(120);
const JOB_PIDS: &str = "32";
const JOB_MEMORY_BYTES: &str = "1073741824";
pub(crate) const PROFILE: &str = "bubblewrap 0.9.0; per-job cgroup 32 tasks/1 GiB; readonly workspace; private pid/net/home/build/tmp; socket/connect seccomp deny";

type LaunchGate<'a> = dyn Fn(&mut Command) -> io::Result<Child> + 'a;

#[cfg(test)]
static JOB_START_OBSERVER: Mutex<Option<(PathBuf, mpsc::Sender<()>)>> = Mutex::new(None);

/// A fixture can wait for the real bwrap child before revoking a grant.
#[cfg(test)]
pub(crate) fn observe_job_start(root: &Path) -> Receiver<()> {
    let (sender, receiver) = mpsc::channel();
    *JOB_START_OBSERVER.lock().unwrap() = Some((root.to_path_buf(), sender));
    receiver
}
// Bubblewrap binds the pinned root after the host mount-table check. Recheck
// inside its private mount namespace before any workspace-controlled program
// starts, closing a host mount change during that setup interval.
const MOUNT_GUARD: &str = r#"import os, sys
with open('/proc/self/mountinfo', 'rb') as mounts:
    if any(line.split()[4].startswith(b'/workspace/') for line in mounts):
        os.write(2, b'Nested workspace mount denied before diagnostic\n')
        os._exit(125)
os.execv(sys.argv[1], sys.argv[1:])
"#;

/// One disposable cgroup bounds all descendants, including a hostile Cargo
/// build script. The child joins before exec; no diagnostic can fork outside
/// this per-job process and memory budget. An undelegated host fails closed.
struct JobCgroup {
    path: PathBuf,
    procs: File,
}

impl JobCgroup {
    fn create() -> io::Result<Self> {
        let hierarchy = Path::new("/sys/fs/cgroup");
        let membership = fs::read_to_string("/proc/self/cgroup")?;
        let current = membership
            .lines()
            .find_map(|line| line.strip_prefix("0::/"))
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::Unsupported, "cgroup v2 is unavailable")
            })?;
        let parent = hierarchy
            .join(current)
            .parent()
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::Unsupported, "No delegated cgroup parent")
            })?
            .canonicalize()?;
        if !parent.starts_with(hierarchy) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Cgroup parent escapes the unified hierarchy",
            ));
        }
        let controllers = fs::read_to_string(parent.join("cgroup.subtree_control"))?;
        if !controllers.split_whitespace().any(|item| item == "pids")
            || !controllers.split_whitespace().any(|item| item == "memory")
        {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Per-job process and memory controllers are unavailable",
            ));
        }
        let mut random = [0_u8; 16];
        File::open("/dev/urandom")?.read_exact(&mut random)?;
        let name = format!(
            "dope-mentor-{}",
            random
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        let path = parent.join(name);
        fs::create_dir(&path)?;
        let setup = (|| -> io::Result<File> {
            fs::write(path.join("pids.max"), JOB_PIDS)?;
            fs::write(path.join("memory.max"), JOB_MEMORY_BYTES)?;
            fs::write(path.join("memory.swap.max"), "0")?;
            OpenOptions::new()
                .write(true)
                .open(path.join("cgroup.procs"))
        })();
        match setup {
            Ok(procs) => Ok(Self { path, procs }),
            Err(error) => {
                let _ = fs::remove_dir(&path);
                Err(error)
            }
        }
    }

    fn kill(&self) -> io::Result<()> {
        fs::write(self.path.join("cgroup.kill"), "1")
    }
}

impl Drop for JobCgroup {
    fn drop(&mut self) {
        // PID-namespace cleanup normally empties the group. This also reaps
        // any process that escaped the immediate bwrap parent on an error.
        let _ = self.kill();
        for _ in 0..100 {
            if fs::remove_dir(&self.path).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        tracing::warn!(path = %self.path.display(), "Sandbox cgroup cleanup did not finish");
    }
}

/// A pinned root identity; the selected path cannot be swapped after this open.
pub(crate) struct SandboxRoot {
    directory: File,
    path: PathBuf,
    device: u64,
    inode: u64,
}

impl SandboxRoot {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        if fs::canonicalize(path)? != path {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Sandbox root must use a canonical path",
            ));
        }
        let before = fs::symlink_metadata(path)?;
        if !before.file_type().is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Sandbox root must be a directory without a final symlink",
            ));
        }
        let directory = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        let after = directory.metadata()?;
        if before.dev() != after.dev() || before.ino() != after.ino() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Sandbox root changed while opening",
            ));
        }
        Ok(Self {
            directory,
            path: fs::canonicalize(path)?,
            device: after.dev(),
            inode: after.ino(),
        })
    }

    pub(crate) fn identity(&self) -> (u64, u64) {
        (self.device, self.inode)
    }

    fn unchanged(&self) -> io::Result<()> {
        let current = fs::symlink_metadata(&self.path)?;
        if !current.is_dir() || current.dev() != self.device || current.ino() != self.inode {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Sandbox root was re-linked",
            ));
        }
        Ok(())
    }
}

/// Only these exact read-only diagnostics can be requested by policy code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Diagnostic {
    GitStatus,
    GitDiff,
    CargoVersion,
    CargoCheckLocked,
    CargoTestLocked,
}

impl Diagnostic {
    pub(crate) fn argv(&self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::GitStatus => (
                "/usr/bin/git",
                &["-c", "core.pager=cat", "status", "--short"],
            ),
            Self::GitDiff => (
                "/usr/bin/git",
                &["-c", "core.pager=cat", "diff", "--no-ext-diff"],
            ),
            Self::CargoVersion => ("/toolchain/bin/cargo", &["--version"]),
            Self::CargoCheckLocked => ("/toolchain/bin/cargo", &["check", "--locked", "--offline"]),
            Self::CargoTestLocked => ("/toolchain/bin/cargo", &["test", "--locked", "--offline"]),
        }
    }

    /// The model supplies both fields, but neither becomes command authority.
    /// Only a byte-for-byte match to one fixed profile is accepted.
    pub(crate) fn parse(arguments: &str) -> io::Result<Self> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Proposal {
            executable: String,
            argv: Vec<String>,
        }
        let proposal: Proposal = serde_json::from_str(arguments).map_err(io::Error::other)?;
        for diagnostic in [
            Self::GitStatus,
            Self::GitDiff,
            Self::CargoVersion,
            Self::CargoCheckLocked,
            Self::CargoTestLocked,
        ] {
            let (executable, argv) = diagnostic.argv();
            if proposal.executable == executable
                && proposal
                    .argv
                    .iter()
                    .map(String::as_str)
                    .eq(argv.iter().copied())
            {
                return Ok(diagnostic);
            }
        }
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Diagnostic command is not allowed",
        ))
    }
}

/// The optional trusted sysroot is mounted alone, never a user's entire Rust home.
pub(crate) struct SandboxToolchain(SandboxRoot);

impl SandboxToolchain {
    pub(crate) fn discover() -> io::Result<Self> {
        // Resolve the one qualified stable sysroot without invoking a caller-PATH
        // program outside the sandbox or mounting the surrounding Rust home.
        let path = owner_home()?.join(format!(
            ".rustup/toolchains/stable-{}-unknown-linux-gnu",
            std::env::consts::ARCH
        ));
        let root = SandboxRoot::open(&path)?;
        if root.path != path {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Rust sysroot is linked elsewhere",
            ));
        }
        for name in ["cargo", "rustc"] {
            if !fs::symlink_metadata(root.path.join("bin").join(name))?
                .file_type()
                .is_file()
            {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Rust sysroot has no direct cargo/rustc binary",
                ));
            }
        }
        if !fs::symlink_metadata("/usr/bin/x86_64-linux-gnu-gcc-13")?
            .file_type()
            .is_file()
        {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Qualified Rust linker is unavailable",
            ));
        }
        Ok(Self(root))
    }
}

fn owner_home() -> io::Result<PathBuf> {
    let uid = unsafe { libc::geteuid() };
    let mut record = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut found = std::ptr::null_mut();
    let mut buffer = vec![0_u8; 4096];
    let code = unsafe {
        libc::getpwuid_r(
            uid,
            record.as_mut_ptr(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            &mut found,
        )
    };
    if code != 0 || found.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Cannot resolve owner home",
        ));
    }
    let record = unsafe { record.assume_init() };
    let bytes = unsafe { CStr::from_ptr(record.pw_dir) }.to_bytes().to_vec();
    Ok(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

pub(crate) struct SandboxRequest<'a> {
    pub(crate) operation_id: u64,
    pub(crate) root: &'a SandboxRoot,
    pub(crate) toolchain: Option<&'a SandboxToolchain>,
    pub(crate) diagnostic: Diagnostic,
    pub(crate) deadline: Instant,
    pub(crate) output_cap: usize,
    pub(crate) cancelled: &'a AtomicBool,
    /// Optional daemon scope gate, held through the actual child spawn.
    /// Fixture callers without a router use the runner's own checks.
    pub(crate) launch_gate: Option<&'a LaunchGate<'a>>,
}

pub(crate) struct SandboxResult {
    pub(crate) operation_id: u64,
    pub(crate) profile: String,
    pub(crate) exit_code: Option<i32>,
    pub(crate) signal: Option<i32>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) truncated: bool,
    pub(crate) elapsed: Duration,
}

/// Check the host's exact qualified profile before granting terminal access.
/// The job repeats these checks immediately before execution.
pub(crate) fn preflight(root: &SandboxRoot) -> io::Result<()> {
    root.unchanged()?;
    reject_nested_mounts(&root.path)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let cancelled = AtomicBool::new(false);
    verify_bwrap(Path::new(BWRAP), deadline, &cancelled)?;
    probe_namespace(None, deadline, &cancelled)?;
    let _cgroup = JobCgroup::create()?;
    Ok(())
}

/// Runs only after all sandbox prerequisites have been checked; any failure executes nothing.
pub(crate) fn run(request: SandboxRequest<'_>) -> io::Result<SandboxResult> {
    if request.operation_id == 0
        || request.output_cap == 0
        || request.output_cap > MAX_OUTPUT
        || request.deadline <= Instant::now()
        || request.deadline > Instant::now() + MAX_DURATION
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid diagnostic limits",
        ));
    }
    if request.cancelled.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Diagnostic was cancelled",
        ));
    }
    request.root.unchanged()?;
    reject_nested_mounts(&request.root.path)?;
    verify_bwrap(Path::new(BWRAP), request.deadline, request.cancelled)?;
    probe_namespace(None, request.deadline, request.cancelled)?;
    let (program, args) = request.diagnostic.argv();
    if program.starts_with("/toolchain/") {
        let sysroot = request.toolchain.ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, "Rust sysroot is unavailable")
        })?;
        sysroot.0.unchanged()?;
        reject_nested_mounts(&sysroot.0.path)?;
    }
    let result = run_contained(
        request.operation_id,
        request.root,
        request.toolchain,
        program,
        args,
        SandboxLimits {
            deadline: request.deadline,
            output_cap: request.output_cap,
            cancelled: request.cancelled,
            launch_gate: request.launch_gate,
        },
    )?;
    if result.exit_code == Some(125) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Nested workspace mount appeared during sandbox setup",
        ));
    }
    Ok(result)
}

struct SandboxLimits<'a> {
    deadline: Instant,
    output_cap: usize,
    cancelled: &'a AtomicBool,
    launch_gate: Option<&'a LaunchGate<'a>>,
}

fn run_contained(
    operation_id: u64,
    root: &SandboxRoot,
    toolchain: Option<&SandboxToolchain>,
    program: &str,
    args: &[&str],
    limits: SandboxLimits<'_>,
) -> io::Result<SandboxResult> {
    let SandboxLimits {
        deadline,
        output_cap,
        cancelled,
        launch_gate,
    } = limits;
    let started = Instant::now();
    let network_filter = deny_socket_connections()?;
    let mut command = Command::new(BWRAP);
    command.args([
        "--unshare-user",
        "--unshare-pid",
        "--unshare-net",
        "--unshare-ipc",
        "--unshare-uts",
        "--disable-userns",
        "--assert-userns-disabled",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--setenv",
        "HOME",
        "/home/sandbox",
        "--setenv",
        "PATH",
        "/toolchain/bin:/usr/bin:/bin",
        "--setenv",
        "CARGO_HOME",
        "/home/sandbox/.cargo",
        "--setenv",
        "CARGO_TARGET_DIR",
        "/build",
        "--setenv",
        "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER",
        "/usr/bin/x86_64-linux-gnu-gcc-13",
        "--setenv",
        "GIT_CONFIG_NOSYSTEM",
        "1",
        "--setenv",
        "GIT_CONFIG_GLOBAL",
        "/dev/null",
        "--setenv",
        "GIT_OPTIONAL_LOCKS",
        "0",
        "--dir",
        "/usr",
        "--ro-bind",
        "/usr/bin",
        "/usr/bin",
        "--ro-bind",
        "/usr/lib",
        "/usr/lib",
        "--ro-bind",
        "/usr/lib64",
        "/usr/lib64",
        "--ro-bind",
        "/usr/libexec",
        "/usr/libexec",
        "--symlink",
        "usr/bin",
        "/bin",
        "--symlink",
        "usr/lib",
        "/lib",
        "--symlink",
        "usr/lib64",
        "/lib64",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--size",
        "67108864",
        "--tmpfs",
        "/tmp",
        "--size",
        "268435456",
        "--tmpfs",
        "/build",
        "--size",
        "33554432",
        "--tmpfs",
        "/home",
        "--dir",
        "/home/sandbox",
        "--ro-bind-fd",
    ]);
    command
        .arg(root.directory.as_raw_fd().to_string())
        .arg("/workspace");
    if let Some(sysroot) = toolchain {
        command
            .arg("--ro-bind-fd")
            .arg(sysroot.0.directory.as_raw_fd().to_string())
            .arg("/toolchain");
    }
    command
        .arg("--seccomp")
        .arg(network_filter.as_raw_fd().to_string());
    command
        .args([
            "--chdir",
            "/workspace",
            "--",
            "/usr/bin/python3",
            "-I",
            "-S",
            "-c",
            MOUNT_GUARD,
            program,
        ])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(test)]
    command.env("DOPE_SANDBOX_TEST_SECRET", "host-only");
    let root_fd = root.directory.as_raw_fd();
    let toolchain_fd = toolchain.map(|item| item.0.directory.as_raw_fd());
    let filter_fd = network_filter.as_raw_fd();
    // RLIMIT_NPROC remains a second ceiling. The cgroup below provides the
    // actual per-job bound without counting unrelated owner processes.
    let process_limit = current_uid_tasks()?.saturating_add(64).min(4096);
    let job_cgroup = JobCgroup::create()?;
    let cgroup_fd = job_cgroup.procs.as_raw_fd();
    // File descriptors are the mount authority. Keep them through exec only for bwrap setup.
    unsafe {
        command.pre_exec(move || {
            // "0" moves this child itself into the new cgroup before bwrap
            // can exec or start any sandbox command.
            if libc::write(cgroup_fd, b"0".as_ptr().cast(), 1) != 1 {
                return Err(io::Error::last_os_error());
            }
            // The daemon may hold private database and IPC descriptors. Mark every
            // inherited descriptor close-on-exec, then allow only bwrap's three
            // explicit setup inputs through the first exec.
            if libc::syscall(
                libc::SYS_close_range,
                3_u32,
                u32::MAX,
                libc::CLOSE_RANGE_CLOEXEC,
            ) < 0
            {
                return Err(io::Error::last_os_error());
            }
            for fd in [Some(root_fd), toolchain_fd, Some(filter_fd)]
                .into_iter()
                .flatten()
            {
                if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            set_limit(libc::RLIMIT_CORE, 0)?;
            set_limit(libc::RLIMIT_NOFILE, 64)?;
            set_limit(libc::RLIMIT_NPROC, process_limit)?;
            set_limit(libc::RLIMIT_FSIZE, 256 * 1024 * 1024)?;
            set_limit(libc::RLIMIT_AS, 2 * 1024 * 1024 * 1024)?;
            set_limit(libc::RLIMIT_CPU, 120)?;
            Ok(())
        });
    }
    check_ready(deadline, cancelled)?;
    // The final grant check and spawn share one router lock. Revocation that
    // wins this lock prevents a child; revocation afterward cancels its job.
    let mut child = ChildGuard(match launch_gate {
        Some(gate) => gate(&mut command)?,
        None => command.spawn()?,
    });
    #[cfg(test)]
    if let Ok(mut observer) = JOB_START_OBSERVER.lock()
        && observer
            .as_ref()
            .is_some_and(|(path, _)| path == &root.path)
        && let Some((_, sender)) = observer.take()
    {
        let _ = sender.send(());
    }
    check_ready(deadline, cancelled)?;
    let overflow = Arc::new(AtomicBool::new(false));
    let remaining = Arc::new(AtomicUsize::new(output_cap));
    let stdout_reader = read_bounded(
        child.0.stdout.take().unwrap(),
        Arc::clone(&remaining),
        Arc::clone(&overflow),
    );
    let stderr_reader = read_bounded(
        child.0.stderr.take().unwrap(),
        remaining,
        Arc::clone(&overflow),
    );
    let status = loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Diagnostic was cancelled",
            ));
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Diagnostic timed out",
            ));
        }
        if overflow.load(Ordering::Acquire) {
            let _ = child.stop();
            break child.0.wait()?;
        }
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        thread::sleep(Duration::from_millis(10));
    };
    // Close all descendant pipe writers even if bwrap's parent has already
    // exited. The readers can then settle before the result is returned.
    job_cgroup.kill()?;
    // A pipe still held open after the namespace init exits is a containment
    // failure. Never wait forever or return successful output in that state.
    let stdout = receive_output(stdout_reader)?;
    let stderr = receive_output(stderr_reader)?;
    Ok(SandboxResult {
        operation_id,
        profile: PROFILE.into(),
        exit_code: status.code(),
        signal: status.signal(),
        stdout,
        stderr,
        truncated: overflow.load(Ordering::Acquire),
        elapsed: started.elapsed(),
    })
}

/// Deny both IP sockets and filesystem Unix-socket connections. A private
/// network namespace alone still permits access to sockets mounted in a root.
#[cfg(target_arch = "x86_64")]
fn deny_socket_connections() -> io::Result<File> {
    use libc::{BPF_ABS, BPF_JEQ, BPF_JMP, BPF_JSET, BPF_K, BPF_LD, BPF_RET, BPF_W, sock_filter};

    let instructions = [
        sock_filter {
            code: (BPF_LD | BPF_W | BPF_ABS) as u16,
            jt: 0,
            jf: 0,
            k: 4,
        },
        sock_filter {
            code: (BPF_JMP | BPF_JEQ | BPF_K) as u16,
            jt: 1,
            jf: 0,
            k: 0xc000_003e,
        },
        sock_filter {
            code: (BPF_RET | BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_KILL_PROCESS,
        },
        sock_filter {
            code: (BPF_LD | BPF_W | BPF_ABS) as u16,
            jt: 0,
            jf: 0,
            k: 0,
        },
        // x32 shares AUDIT_ARCH_X86_64 but sets this syscall bit. Deny that
        // ABI wholesale so its socket numbers cannot evade the native checks.
        sock_filter {
            code: (BPF_JMP | BPF_JSET | BPF_K) as u16,
            jt: 0,
            jf: 1,
            k: 0x4000_0000,
        },
        sock_filter {
            code: (BPF_RET | BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
        },
        sock_filter {
            code: (BPF_JMP | BPF_JEQ | BPF_K) as u16,
            jt: 0,
            jf: 1,
            k: libc::SYS_socket as u32,
        },
        sock_filter {
            code: (BPF_RET | BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
        },
        sock_filter {
            code: (BPF_JMP | BPF_JEQ | BPF_K) as u16,
            jt: 0,
            jf: 1,
            k: libc::SYS_connect as u32,
        },
        sock_filter {
            code: (BPF_RET | BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
        },
        // io_uring can issue socket operations without a direct socket syscall.
        sock_filter {
            code: (BPF_JMP | BPF_JEQ | BPF_K) as u16,
            jt: 0,
            jf: 1,
            k: libc::SYS_io_uring_setup as u32,
        },
        sock_filter {
            code: (BPF_RET | BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
        },
        sock_filter {
            code: (BPF_RET | BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ALLOW,
        },
    ];
    let fd = unsafe { libc::memfd_create(c"dope-sandbox-seccomp".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut file = unsafe { File::from_raw_fd(fd) };
    let bytes = unsafe {
        std::slice::from_raw_parts(
            instructions.as_ptr().cast::<u8>(),
            std::mem::size_of_val(&instructions),
        )
    };
    file.write_all(bytes)?;
    file.seek(SeekFrom::Start(0))?;
    Ok(file)
}

#[cfg(not(target_arch = "x86_64"))]
fn deny_socket_connections() -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Sandbox seccomp profile is only qualified on x86_64",
    ))
}

fn set_limit(resource: libc::__rlimit_resource_t, value: u64) -> io::Result<()> {
    let limit = libc::rlimit {
        rlim_cur: value,
        rlim_max: value,
    };
    if unsafe { libc::setrlimit(resource, &limit) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn read_bounded<R: Read + Send + 'static>(
    mut reader: R,
    remaining: Arc<AtomicUsize>,
    overflow: Arc<AtomicBool>,
) -> Receiver<io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let result = (|| {
            let mut output = Vec::new();
            let mut chunk = [0_u8; 4096];
            loop {
                let count = reader.read(&mut chunk)?;
                if count == 0 {
                    break;
                }
                let available = remaining
                    .try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                        Some(left.saturating_sub(count))
                    })
                    .unwrap();
                output.extend_from_slice(&chunk[..count.min(available)]);
                if count > available {
                    overflow.store(true, Ordering::Release);
                }
            }
            Ok(output)
        })();
        let _ = sender.send(result);
    });
    receiver
}

fn receive_output(receiver: Receiver<io::Result<Vec<u8>>>) -> io::Result<Vec<u8>> {
    receiver
        .recv_timeout(Duration::from_secs(1))
        .map_err(|_| io::Error::other("Sandbox pipe remained open after its process exited"))?
}

fn current_uid_tasks() -> io::Result<u64> {
    let uid = unsafe { libc::geteuid() };
    let mut count = 0_u64;
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().parse::<u32>().is_err() {
            continue;
        }
        if entry.metadata().is_ok_and(|metadata| metadata.uid() == uid) {
            // Linux enforces RLIMIT_NPROC against tasks (threads), not just PIDs.
            if let Ok(tasks) = fs::read_dir(entry.path().join("task")) {
                count += tasks.count() as u64;
            }
        }
    }
    Ok(count)
}

fn reject_nested_mounts(root: &Path) -> io::Result<()> {
    let mountinfo = fs::read_to_string("/proc/self/mountinfo")?;
    for line in mountinfo.lines() {
        let mountpoint = line
            .split_ascii_whitespace()
            .nth(4)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Malformed mount table"))?;
        let mountpoint = unescape_mount_path(mountpoint)?;
        if mountpoint != root && mountpoint.starts_with(root) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Nested mounts cannot enter a diagnostic sandbox",
            ));
        }
    }
    Ok(())
}

fn unescape_mount_path(raw: &str) -> io::Result<PathBuf> {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            if index + 3 >= bytes.len()
                || !bytes[index + 1..index + 4].iter().all(u8::is_ascii_digit)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Malformed mount path escape",
                ));
            }
            let octal = std::str::from_utf8(&bytes[index + 1..index + 4]).unwrap();
            let value = u8::from_str_radix(octal, 8).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "Malformed mount path escape")
            })?;
            decoded.push(value);
            index += 4;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    Ok(PathBuf::from(std::ffi::OsString::from_vec(decoded)))
}

fn verify_bwrap(path: &Path, deadline: Instant, cancelled: &AtomicBool) -> io::Result<()> {
    if !path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Bubblewrap is unavailable",
        ));
    }
    let mut command = Command::new(path);
    command.arg("--version");
    let (status, stdout) = run_preflight(command, deadline, cancelled)?;
    if !status.success() || stdout != b"bubblewrap 0.9.0\n" {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Bubblewrap version has not been qualified",
        ));
    }
    Ok(())
}

fn probe_namespace(
    process_limit: Option<u64>,
    deadline: Instant,
    cancelled: &AtomicBool,
) -> io::Result<()> {
    let mut command = Command::new(BWRAP);
    command.args([
        "--unshare-user",
        "--unshare-pid",
        "--unshare-net",
        "--unshare-ipc",
        "--unshare-uts",
        "--disable-userns",
        "--assert-userns-disabled",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--ro-bind",
        "/usr",
        "/usr",
        "--ro-bind",
        "/bin",
        "/bin",
        "--ro-bind",
        "/lib",
        "/lib",
        "--ro-bind",
        "/lib64",
        "/lib64",
        "--proc",
        "/proc",
        "--",
        "/usr/bin/true",
    ]);
    if let Some(limit) = process_limit {
        unsafe {
            command.pre_exec(move || set_limit(libc::RLIMIT_NPROC, limit));
        }
    }
    if !run_preflight(command, deadline, cancelled)?.0.success() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Required sandbox namespaces are unavailable",
        ));
    }
    Ok(())
}

fn check_ready(deadline: Instant, cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Diagnostic was cancelled",
        ));
    }
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Diagnostic timed out",
        ));
    }
    Ok(())
}

/// Preflight subprocesses share the request deadline and cancellation token.
fn run_preflight(
    mut command: Command,
    deadline: Instant,
    cancelled: &AtomicBool,
) -> io::Result<(ExitStatus, Vec<u8>)> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    check_ready(deadline, cancelled)?;
    let mut child = ChildGuard(command.spawn()?);
    let overflow = Arc::new(AtomicBool::new(false));
    let output = read_bounded(
        child.0.stdout.take().unwrap(),
        Arc::new(AtomicUsize::new(512)),
        Arc::clone(&overflow),
    );
    let status = loop {
        check_ready(deadline, cancelled)?;
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        thread::sleep(Duration::from_millis(10));
    };
    let stdout = receive_output(output)?;
    if overflow.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Sandbox preflight output was oversized",
        ));
    }
    Ok((status, stdout))
}

struct ChildGuard(Child);

impl ChildGuard {
    fn stop(&mut self) -> io::Result<()> {
        match self.0.kill() {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::InvalidInput => Ok(()),
            Err(error) => Err(error),
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.stop();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::os::unix::fs::symlink;
    use std::os::unix::net::UnixListener;

    #[test]
    fn diagnostic_policy_accepts_only_fixed_executable_and_argv() {
        assert_eq!(
            Diagnostic::parse(
                r#"{"executable":"/usr/bin/git","argv":["-c","core.pager=cat","status","--short"]}"#
            )
            .unwrap(),
            Diagnostic::GitStatus
        );
        for proposed in [
            r#"{"executable":"/bin/sh","argv":["-c","id"]}"#,
            r#"{"executable":"/usr/bin/git","argv":["-c","core.pager=cat","status","--short; id"]}"#,
            r#"{"executable":"/toolchain/bin/cargo","argv":["test","--locked"]}"#,
            r#"{"executable":"/usr/bin/git","argv":["-c","core.pager=cat","status","--short"],"cwd":"/tmp"}"#,
        ] {
            assert!(Diagnostic::parse(proposed).is_err(), "{proposed}");
        }
    }

    #[test]
    fn fixture_git_and_cargo_run_in_pinned_readonly_workspace() {
        let fixture = tempfile::tempdir().unwrap();
        let workspace = fixture.path().join("workspace");
        fs::create_dir(&workspace).unwrap();
        fs::write(workspace.join("README.md"), "fixture\n").unwrap();
        let init = Command::new("/usr/bin/git")
            .args(["init", "-q"])
            .current_dir(&workspace)
            .status()
            .unwrap();
        assert!(init.success());
        let root = SandboxRoot::open(&workspace).unwrap();
        let cancelled = AtomicBool::new(false);
        let status = run(SandboxRequest {
            operation_id: 1,
            root: &root,
            toolchain: None,
            diagnostic: Diagnostic::GitStatus,
            deadline: Instant::now() + Duration::from_secs(10),
            output_cap: 4096,
            cancelled: &cancelled,
            launch_gate: None,
        })
        .unwrap();
        assert_eq!(
            status.exit_code,
            Some(0),
            "{}",
            String::from_utf8_lossy(&status.stderr)
        );
        assert!(String::from_utf8_lossy(&status.stdout).contains("README.md"));

        assert!(
            Command::new("/usr/bin/git")
                .args(["add", "README.md"])
                .current_dir(&workspace)
                .status()
                .unwrap()
                .success()
        );
        assert!(
            Command::new("/usr/bin/git")
                .args([
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "commit",
                    "-q",
                    "-m",
                    "initial"
                ])
                .current_dir(&workspace)
                .status()
                .unwrap()
                .success()
        );
        fs::write(workspace.join("README.md"), "changed fixture\n").unwrap();
        let diff = run(SandboxRequest {
            operation_id: 9,
            root: &root,
            toolchain: None,
            diagnostic: Diagnostic::GitDiff,
            deadline: Instant::now() + Duration::from_secs(10),
            output_cap: 4096,
            cancelled: &cancelled,
            launch_gate: None,
        })
        .unwrap();
        assert_eq!(diff.exit_code, Some(0));
        assert!(String::from_utf8_lossy(&diff.stdout).contains("+changed fixture"));

        let toolchain = SandboxToolchain::discover().unwrap();
        let version = run(SandboxRequest {
            operation_id: 2,
            root: &root,
            toolchain: Some(&toolchain),
            diagnostic: Diagnostic::CargoVersion,
            deadline: Instant::now() + Duration::from_secs(10),
            output_cap: 4096,
            cancelled: &cancelled,
            launch_gate: None,
        })
        .unwrap();
        assert_eq!(
            version.exit_code,
            Some(0),
            "{}",
            String::from_utf8_lossy(&version.stderr)
        );
        assert!(String::from_utf8_lossy(&version.stdout).starts_with("cargo "));

        fs::create_dir(workspace.join("src")).unwrap();
        fs::write(workspace.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(
            workspace.join("Cargo.toml"),
            "[package]\nname = \"sandbox_fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        let lock = Command::new("cargo")
            .args(["generate-lockfile", "--offline"])
            .current_dir(&workspace)
            .status()
            .unwrap();
        assert!(lock.success());
        let check = run(SandboxRequest {
            operation_id: 3,
            root: &root,
            toolchain: Some(&toolchain),
            diagnostic: Diagnostic::CargoCheckLocked,
            deadline: Instant::now() + Duration::from_secs(30),
            output_cap: 4096,
            cancelled: &cancelled,
            launch_gate: None,
        })
        .unwrap();
        assert_eq!(
            check.exit_code,
            Some(0),
            "{}",
            String::from_utf8_lossy(&check.stderr)
        );

        // Cargo runs user-controlled build scripts and tests. Confirm that
        // both execute inside the same read-only, non-networked job sandbox.
        let outside = fixture.path().join("outside-secret");
        fs::write(&outside, "synthetic secret").unwrap();
        let hostile = format!(
            "fn main() {{ assert!(std::fs::read({:?}).is_err()); assert!(std::fs::OpenOptions::new().write(true).open(\"/workspace/README.md\").is_err()); assert!(std::net::TcpStream::connect(\"127.0.0.1:9\").is_err()); println!(\"cargo:warning=hostile build script contained\"); }}",
            outside.to_str().unwrap()
        );
        fs::write(workspace.join("build.rs"), hostile).unwrap();
        fs::write(
            workspace.join("src/lib.rs"),
            "#[test] fn hostile_test_is_contained() { assert!(std::fs::OpenOptions::new().write(true).open(\"/workspace/README.md\").is_err()); assert!(std::net::TcpStream::connect(\"127.0.0.1:9\").is_err()); }",
        )
        .unwrap();
        let test = run(SandboxRequest {
            operation_id: 11,
            root: &root,
            toolchain: Some(&toolchain),
            diagnostic: Diagnostic::CargoTestLocked,
            deadline: Instant::now() + Duration::from_secs(30),
            output_cap: 4096,
            cancelled: &cancelled,
            launch_gate: None,
        })
        .unwrap();
        assert_eq!(
            test.exit_code,
            Some(0),
            "{}",
            String::from_utf8_lossy(&test.stderr)
        );
        assert!(String::from_utf8_lossy(&test.stderr).contains("hostile build script contained"));
        assert_eq!(fs::read(&outside).unwrap(), b"synthetic secret");
        assert_eq!(
            fs::read(workspace.join("README.md")).unwrap(),
            b"changed fixture\n"
        );
    }

    #[test]
    fn fixture_cannot_see_host_paths_network_or_write_workspace() {
        let fixture = tempfile::tempdir().unwrap();
        let workspace = fixture.path().join("workspace");
        fs::create_dir(&workspace).unwrap();
        fs::create_dir(workspace.join("nested")).unwrap();
        let secret = fixture.path().join("host-secret");
        fs::write(&secret, "synthetic credential").unwrap();
        symlink(&secret, workspace.join("escape-link")).unwrap();
        let socket_path = workspace.join("host.sock");
        let _unix_listener = UnixListener::bind(&socket_path).unwrap();
        let secret_file = File::open(&secret).unwrap();
        let secret_fd = secret_file.as_raw_fd();
        assert_eq!(unsafe { libc::fcntl(secret_fd, libc::F_SETFD, 0) }, 0);
        let root = SandboxRoot::open(&workspace).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        let script = r#"
import ctypes, os, socket, subprocess, sys
secret, port, inherited_fd = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
checks = [not os.path.exists(secret), not os.path.exists('/workspace/escape-link')]
checks.append(os.environ.get('DOPE_SANDBOX_TEST_SECRET') is None)
checks.append(os.environ.get('HOME') == '/home/sandbox')
try:
    os.read(inherited_fd, 1)
    checks.append(False)
except OSError:
    checks.append(True)
for path in ['/workspace/new-file', secret]:
    try:
        open(path, 'w').write('escape')
        checks.append(False)
    except OSError:
        checks.append(True)
for family, address in [(socket.AF_INET, ('127.0.0.1', port)), (socket.AF_UNIX, '/workspace/host.sock')]:
    try:
        sock = socket.socket(family, socket.SOCK_STREAM)
        checks.append(sock.connect_ex(address) != 0)
        sock.close()
    except OSError:
        checks.append(True)
native = ctypes.CDLL(None, use_errno=True)
checks.append(native.syscall(0x40000000 | 41, 1, 1, 0) == -1 and ctypes.get_errno() == 1)
checks.append(subprocess.run(['/usr/bin/mount', '-t', 'tmpfs', 'tmpfs', '/workspace/nested'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode != 0)
print('blocked' if all(checks) else 'ESCAPE')
"#;
        let cancelled = AtomicBool::new(false);
        let result = run_contained(
            4,
            &root,
            None,
            "/usr/bin/python3",
            &[
                "-c",
                script,
                secret.to_str().unwrap(),
                &port,
                &secret_fd.to_string(),
            ],
            SandboxLimits {
                deadline: Instant::now() + Duration::from_secs(10),
                output_cap: 4096,
                cancelled: &cancelled,
                launch_gate: None,
            },
        )
        .unwrap();
        assert_eq!(
            result.exit_code,
            Some(0),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.stdout, b"blocked\n");
        assert_eq!(fs::read(&secret).unwrap(), b"synthetic credential");
        assert!(!workspace.join("new-file").exists());
        assert_eq!(
            unsafe { libc::fcntl(secret_fd, libc::F_SETFD, libc::FD_CLOEXEC) },
            0
        );
    }

    #[test]
    fn fixture_caps_output_and_reaps_timeout() {
        let fixture = tempfile::tempdir().unwrap();
        let root = SandboxRoot::open(fixture.path()).unwrap();
        let cancelled = AtomicBool::new(false);
        let noisy = run_contained(
            5,
            &root,
            None,
            "/usr/bin/python3",
            &["-c", "import sys; sys.stdout.write('X' * 100000)"],
            SandboxLimits {
                deadline: Instant::now() + Duration::from_secs(10),
                output_cap: 1024,
                cancelled: &cancelled,
                launch_gate: None,
            },
        )
        .unwrap();
        assert!(noisy.truncated);
        assert!(noisy.stdout.len() + noisy.stderr.len() <= 1024);

        let timeout_marker = format!("dope-sandbox-timeout-{}", std::process::id());
        let timeout_script = r#"
import os, sys, time
pid = os.fork()
if pid == 0:
    os.setsid()
    pid = os.fork()
    if pid != 0:
        os._exit(0)
    os.execv('/usr/bin/python3', ['/usr/bin/python3', '-c', 'import time; time.sleep(30)', sys.argv[1]])
time.sleep(30)
"#;
        let timeout = run_contained(
            6,
            &root,
            None,
            "/usr/bin/python3",
            &["-c", timeout_script, &timeout_marker],
            SandboxLimits {
                deadline: Instant::now() + Duration::from_secs(1),
                output_cap: 1024,
                cancelled: &cancelled,
                launch_gate: None,
            },
        )
        .err()
        .unwrap();
        assert_eq!(timeout.kind(), io::ErrorKind::TimedOut);
        assert_no_process_with_marker(&timeout_marker);
    }

    #[test]
    fn fixture_job_cgroup_limits_forks_before_host_uid_limit() {
        let fixture = tempfile::tempdir().unwrap();
        let root = SandboxRoot::open(fixture.path()).unwrap();
        let cancelled = AtomicBool::new(false);
        let script = r#"
import errno, os, signal, time
children = []
limited = False
for _ in range(48):
    try:
        pid = os.fork()
    except OSError as error:
        limited = error.errno == errno.EAGAIN
        break
    if pid == 0:
        time.sleep(5)
        os._exit(0)
    children.append(pid)
for pid in children:
    os.kill(pid, signal.SIGTERM)
for pid in children:
    os.waitpid(pid, 0)
print(f'{int(limited)} {len(children)}')
"#;
        let result = run_contained(
            10,
            &root,
            None,
            "/usr/bin/python3",
            &["-c", script],
            SandboxLimits {
                deadline: Instant::now() + Duration::from_secs(10),
                output_cap: 1024,
                cancelled: &cancelled,
                launch_gate: None,
            },
        )
        .unwrap();
        assert_eq!(
            result.exit_code,
            Some(0),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let output = String::from_utf8(result.stdout).unwrap();
        let mut values = output.split_whitespace();
        assert_eq!(
            values.next(),
            Some("1"),
            "fork pressure escaped job cap: {output}"
        );
        let children: usize = values.next().unwrap().parse().unwrap();
        assert!(children < 32, "job created too many children: {children}");
    }

    #[test]
    fn fixture_nested_mount_is_rejected_before_launch() {
        if let Some(root) = std::env::var_os("DOPE_NESTED_MOUNT_FIXTURE") {
            let error = reject_nested_mounts(Path::new(&root)).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
            let pinned = SandboxRoot::open(Path::new(&root)).unwrap();
            let cancelled = AtomicBool::new(false);
            let result = run_contained(
                12,
                &pinned,
                None,
                "/usr/bin/true",
                &[],
                SandboxLimits {
                    deadline: Instant::now() + Duration::from_secs(5),
                    output_cap: 1024,
                    cancelled: &cancelled,
                    launch_gate: None,
                },
            )
            .unwrap();
            assert_eq!(result.exit_code, Some(125));
            assert_eq!(
                result.stderr,
                b"Nested workspace mount denied before diagnostic\n"
            );
            return;
        }
        let fixture = tempfile::tempdir().unwrap();
        let nested = fixture.path().join("nested");
        fs::create_dir(&nested).unwrap();
        let program = std::env::current_exe().unwrap();
        let script = r#"
import os, subprocess, sys
root, nested, test_binary = sys.argv[1:]
subprocess.run(['/usr/bin/mount', '-t', 'tmpfs', '-o', 'size=1048576', 'tmpfs', nested], check=True)
environment = os.environ.copy()
environment['DOPE_NESTED_MOUNT_FIXTURE'] = root
result = subprocess.run([test_binary, '--exact', 'tools::terminal_sandbox::tests::fixture_nested_mount_is_rejected_before_launch', '--nocapture'], env=environment)
sys.exit(result.returncode)
"#;
        let result = Command::new("/usr/bin/unshare")
            .args([
                "--user",
                "--map-root-user",
                "--mount",
                "--propagation",
                "private",
                "/usr/bin/python3",
                "-c",
                script,
            ])
            .arg(fixture.path())
            .arg(&nested)
            .arg(program)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "nested mount fixture failed: {} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }

    #[test]
    fn detached_descendants_end_on_parent_exit_and_cancellation() {
        let fixture = tempfile::tempdir().unwrap();
        let root = SandboxRoot::open(fixture.path()).unwrap();
        let marker = format!("dope-sandbox-child-{}", std::process::id());
        let script = r#"
import os, sys
read_end, write_end = os.pipe()
pid = os.fork()
if pid == 0:
    os.close(read_end)
    os.setsid()
    pid = os.fork()
    if pid != 0:
        os._exit(0)
    os.write(write_end, b'1')
    os.close(write_end)
    os.execv('/usr/bin/python3', ['/usr/bin/python3', '-c', 'import time; time.sleep(30)', sys.argv[1]])
os.close(write_end)
if os.read(read_end, 1) != b'1':
    sys.exit(2)
os.waitpid(pid, 0)
print('spawned', flush=True)
"#;
        let cancelled = AtomicBool::new(false);
        let exited = run_contained(
            7,
            &root,
            None,
            "/usr/bin/python3",
            &["-c", script, &marker],
            SandboxLimits {
                deadline: Instant::now() + Duration::from_secs(3),
                output_cap: 1024,
                cancelled: &cancelled,
                launch_gate: None,
            },
        )
        .unwrap();
        assert_eq!(exited.exit_code, Some(0));
        assert_eq!(exited.stdout, b"spawned\n");
        assert_no_process_with_marker(&marker);

        let marker_cancel = format!("{marker}-cancel");
        let waiting_script = format!("{script}\nimport time; time.sleep(30)\n");
        let cancellation = Arc::new(AtomicBool::new(false));
        let trigger = Arc::clone(&cancellation);
        let child_seen = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&child_seen);
        let marker_to_find = marker_cancel.clone();
        thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(2) {
                if process_count_with_marker(&marker_to_find) >= 3 {
                    seen.store(true, Ordering::Release);
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            trigger.store(true, Ordering::Release);
        });
        let interrupted = run_contained(
            8,
            &root,
            None,
            "/usr/bin/python3",
            &["-c", &waiting_script, &marker_cancel],
            SandboxLimits {
                deadline: Instant::now() + Duration::from_secs(3),
                output_cap: 1024,
                cancelled: &cancellation,
                launch_gate: None,
            },
        )
        .err()
        .unwrap();
        assert_eq!(interrupted.kind(), io::ErrorKind::Interrupted);
        assert!(
            child_seen.load(Ordering::Acquire),
            "detached descendant never started"
        );
        assert_no_process_with_marker(&marker_cancel);
    }

    fn assert_no_process_with_marker(marker: &str) {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if process_count_with_marker(marker) == 0 {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "detached sandbox process survived cleanup"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn process_count_with_marker(marker: &str) -> usize {
        fs::read_dir("/proc")
            .unwrap()
            .flatten()
            .filter(|entry| {
                if entry.file_name().to_string_lossy().parse::<u32>().is_err() {
                    return false;
                }
                fs::read(entry.path().join("cmdline")).is_ok_and(|bytes| {
                    bytes
                        .windows(marker.len())
                        .any(|part| part == marker.as_bytes())
                })
            })
            .count()
    }

    #[test]
    fn rejects_missing_sandbox_and_relinked_root() {
        let fixture = tempfile::tempdir().unwrap();
        let cancelled = AtomicBool::new(false);
        assert_eq!(
            verify_bwrap(
                &fixture.path().join("missing"),
                Instant::now() + Duration::from_secs(3),
                &cancelled
            )
            .unwrap_err()
            .kind(),
            io::ErrorKind::Unsupported
        );
        let workspace = fixture.path().join("workspace");
        fs::create_dir(&workspace).unwrap();
        let root = SandboxRoot::open(&workspace).unwrap();
        fs::rename(&workspace, fixture.path().join("moved")).unwrap();
        fs::create_dir(&workspace).unwrap();
        assert_eq!(
            root.unchanged().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            probe_namespace(Some(1), Instant::now() + Duration::from_secs(3), &cancelled)
                .unwrap_err()
                .kind(),
            io::ErrorKind::Unsupported
        );
        assert_eq!(
            unescape_mount_path("/tmp/project\\040name").unwrap(),
            PathBuf::from("/tmp/project name")
        );
        assert!(unescape_mount_path("/tmp/bad\\099").is_err());
    }

    #[test]
    fn cancellation_during_preflight_stops_before_a_diagnostic_can_start() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let trigger = Arc::clone(&cancelled);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            trigger.store(true, Ordering::Release);
        });
        let mut command = Command::new("/usr/bin/sleep");
        command.arg("5");
        let started = Instant::now();
        let error = run_preflight(command, started + Duration::from_secs(3), &cancelled)
            .err()
            .unwrap();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
