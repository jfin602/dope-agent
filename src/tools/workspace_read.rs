//! Bounded project reads from the directory descriptor confirmed at selection.
//! A model path is only a relative name; Linux resolves every component under
//! the pinned root without following symlinks or crossing a mount point.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{FromRawFd, IntoRawFd};
use std::path::{Component, Path};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::projects::selection::RootGrant;

pub(crate) const MAX_READ_BYTES: usize = 4096;
pub(crate) const MAX_OPERATIONS: usize = 4;
pub(crate) const MAX_LIST_ENTRIES: usize = 24;
const MAX_SCANNED_ENTRIES: usize = 256;
const MAX_PATH_BYTES: usize = 512;
const MAX_DEPTH: usize = 16;
pub(crate) const MAX_TIME: Duration = Duration::from_secs(5);

// Linux openat2 flags. Unsupported kernels fail closed at the syscall.
const RESOLVE_NO_XDEV: u64 = 0x01;
const RESOLVE_NO_MAGICLINKS: u64 = 0x02;
const RESOLVE_NO_SYMLINKS: u64 = 0x04;
const RESOLVE_BENEATH: u64 = 0x08;

#[repr(C)]
struct OpenHow {
    flags: u64,
    mode: u64,
    resolve: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PathArgs {
    pub(crate) path: String,
}

pub(crate) fn parse(raw: &str, allow_root: bool) -> io::Result<String> {
    let args: PathArgs = serde_json::from_str(raw)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    validate(&args.path, allow_root)?;
    Ok(args.path)
}

fn validate(path: &str, allow_root: bool) -> io::Result<()> {
    if path.len() > MAX_PATH_BYTES || path.as_bytes().contains(&0) {
        return Err(invalid_path());
    }
    if allow_root && path == "." {
        return Ok(());
    }
    let parsed = Path::new(path);
    let mut depth = 0;
    for component in parsed.components() {
        match component {
            Component::Normal(_) => depth += 1,
            _ => return Err(invalid_path()),
        }
    }
    // Reject repeated separators, trailing separators, and the syntactically
    // normalized forms of dot components too. The model cannot choose an
    // alternate spelling that means a different authorization scope.
    if depth == 0
        || depth > MAX_DEPTH
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(invalid_path());
    }
    Ok(())
}

fn invalid_path() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "Invalid relative project path")
}

pub(crate) fn open_beneath(root: &RootGrant, path: &str, directory: bool) -> io::Result<File> {
    root.check_current()?;
    validate(path, directory)?;
    let path = CString::new(path).map_err(|_| invalid_path())?;
    let how = OpenHow {
        flags: (libc::O_RDONLY
            | libc::O_NONBLOCK
            | libc::O_CLOEXEC
            | libc::O_NOFOLLOW
            | if directory { libc::O_DIRECTORY } else { 0 }) as u64,
        mode: 0,
        resolve: RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS | RESOLVE_NO_XDEV,
    };
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            root.directory_fd(),
            path.as_ptr(),
            &how,
            std::mem::size_of::<OpenHow>(),
        )
    };
    if fd < 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ENOSYS) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Secure project reads require Linux openat2",
            ));
        }
        return Err(error);
    }
    let file = unsafe { File::from_raw_fd(fd as i32) };
    let metadata = file.metadata()?;
    if !(if directory {
        metadata.is_dir()
    } else {
        metadata.is_file()
    }) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Project path is not the requested regular file or directory",
        ));
    }
    // A rename of the selected root revokes the grant even if its old
    // descriptor still points at readable bytes.
    root.check_current()?;
    Ok(file)
}

pub(crate) fn read(root: &RootGrant, path: &str, deadline: Instant) -> io::Result<(String, bool)> {
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Project read timed out",
        ));
    }
    let mut file = open_beneath(root, path, false)?;
    let mut bytes = Vec::new();
    (&mut file)
        .take((MAX_READ_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Project read timed out",
        ));
    }
    let truncated = bytes.len() > MAX_READ_BYTES;
    bytes.truncate(MAX_READ_BYTES);
    if bytes
        .iter()
        .any(|byte| byte.is_ascii_control() && !matches!(byte, b'\n' | b'\r' | b'\t'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Binary project file",
        ));
    }
    let valid = match std::str::from_utf8(&bytes) {
        Ok(_) => bytes.len(),
        Err(error) if truncated && error.error_len().is_none() => error.valid_up_to(),
        Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidData, error)),
    };
    bytes.truncate(valid);
    root.check_current()?;
    Ok((
        String::from_utf8(bytes).map_err(io::Error::other)?,
        truncated,
    ))
}

/// Public selection invokes this before changing the active brain. A kernel
/// without the required resolver cannot create a project read grant.
pub(crate) fn verify_root(root: &RootGrant) -> io::Result<()> {
    let _directory = open_beneath(root, ".", true)?;
    Ok(())
}

/// Listing uses readdir on the opened directory itself; it never reopens a
/// path through /proc/self/fd or trusts a directory entry's type hint.
pub(crate) fn list(
    root: &RootGrant,
    path: &str,
    deadline: Instant,
) -> io::Result<(Vec<String>, bool)> {
    let directory = open_beneath(root, path, true)?;
    let fd = directory.into_raw_fd();
    let stream = unsafe { libc::fdopendir(fd) };
    if stream.is_null() {
        let error = io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(error);
    }
    let _guard = DirStream(stream);
    let mut names = Vec::new();
    let mut scanned = 0;
    let mut truncated = false;
    loop {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Project listing timed out",
            ));
        }
        // POSIX reports end-of-directory and an error with the same null
        // pointer. Clear errno so a partial list is never mistaken for success.
        unsafe { *libc::__errno_location() = 0 };
        let entry = unsafe { libc::readdir(stream) };
        if entry.is_null() {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(0) {
                return Err(error);
            }
            break;
        }
        let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
        if name.to_bytes() == b"." || name.to_bytes() == b".." {
            continue;
        }
        scanned += 1;
        if scanned > MAX_SCANNED_ENTRIES || names.len() >= MAX_LIST_ENTRIES {
            truncated = true;
            break;
        }
        let Ok(name) = name.to_str() else { continue };
        let child = if path == "." {
            name.to_owned()
        } else {
            format!("{path}/{name}")
        };
        if validate(&child, false).is_err() {
            continue;
        }
        // Only reveal names that resolve to regular files or directories
        // within this filesystem. Symlinks, sockets and device nodes vanish.
        let kind = if open_beneath(root, &child, false).is_ok() {
            "file"
        } else if open_beneath(root, &child, true).is_ok() {
            "directory"
        } else {
            continue;
        };
        names.push(format!("{name} ({kind})"));
    }
    names.sort();
    root.check_current()?;
    Ok((names, truncated))
}

struct DirStream(*mut libc::DIR);

impl Drop for DirStream {
    fn drop(&mut self) {
        unsafe { libc::closedir(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::engine::ContextEngine;
    use crate::projects::{Registry, selection::BrainRouter};
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::sync::{Arc, Mutex};

    fn fixture() -> (tempfile::TempDir, Arc<BrainRouter>, Registry, String) {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join(".config/dope-agent");
        fs::create_dir_all(home.parent().unwrap()).unwrap();
        fs::set_permissions(home.parent().unwrap(), fs::Permissions::from_mode(0o700)).unwrap();
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join(".hidden"), "hidden\n").unwrap();
        fs::write(root.join("binary"), b"a\0b").unwrap();
        let registry = Registry::new(home);
        let project = registry.create_existing("Fixture", &root).unwrap();
        let router =
            BrainRouter::new(Arc::new(Mutex::new(ContextEngine::transient().unwrap()))).unwrap();
        router.select_project(&registry, &project.id).unwrap();
        (temp, router, registry, project.id)
    }

    #[test]
    fn only_bounded_regular_files_under_confirmed_root() {
        let (temp, router, _, _) = fixture();
        let grant = router.admit().unwrap().root_grant.clone().unwrap();
        let deadline = Instant::now() + MAX_TIME;
        assert_eq!(
            read(&grant, "src/main.rs", deadline).unwrap().0,
            "fn main() {}\n"
        );
        assert_eq!(read(&grant, ".hidden", deadline).unwrap().0, "hidden\n");
        assert!(read(&grant, "binary", deadline).is_err());
        for path in [
            "/etc/passwd",
            "../outside",
            "src/../.hidden",
            "src//main.rs",
            "./.hidden",
        ] {
            assert!(read(&grant, path, deadline).is_err(), "{path}");
        }
        let outside = temp.path().join("outside");
        fs::write(&outside, "secret").unwrap();
        symlink(&outside, grant.root.join("escape")).unwrap();
        symlink("src/main.rs", grant.root.join("inside-link")).unwrap();
        symlink("/proc", grant.root.join("proc-link")).unwrap();
        let fifo = CString::new(grant.root.join("pipe").as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert!(read(&grant, "escape", deadline).is_err());
        assert!(read(&grant, "inside-link", deadline).is_err());
        assert!(read(&grant, "proc-link/self/environ", deadline).is_err());
        assert!(read(&grant, "pipe", deadline).is_err());
        assert!(read(&grant, "src", deadline).is_err());
        let (entries, _) = list(&grant, ".", deadline).unwrap();
        assert!(entries.iter().any(|name| name == "src (directory)"));
        assert!(!entries.iter().any(|name| name.starts_with("escape")));
        assert!(!entries.iter().any(|name| name.starts_with("pipe")));
    }

    #[test]
    fn root_replacement_revokes_existing_descriptor() {
        let (temp, router, _, _) = fixture();
        let grant = router.admit().unwrap().root_grant.clone().unwrap();
        let moved = temp.path().join("moved");
        fs::rename(&grant.root, &moved).unwrap();
        fs::create_dir(&grant.root).unwrap();
        assert!(read(&grant, "src/main.rs", Instant::now() + MAX_TIME).is_err());
    }

    #[test]
    fn validates_model_arguments_and_utf8_boundary() {
        assert_eq!(
            parse(r#"{"path":"src/main.rs"}"#, false).unwrap(),
            "src/main.rs"
        );
        for raw in [
            r#"{"path":"../x"}"#,
            r#"{"path":"/etc/passwd"}"#,
            r#"{"path":"x","other":1}"#,
        ] {
            assert!(parse(raw, false).is_err());
        }
        let (_temp, router, _, _) = fixture();
        let grant = router.admit().unwrap().root_grant.clone().unwrap();
        fs::write(
            grant.root.join("large"),
            format!("{}élast", "a".repeat(MAX_READ_BYTES - 1)),
        )
        .unwrap();
        let (text, truncated) = read(&grant, "large", Instant::now() + MAX_TIME).unwrap();
        assert_eq!(text.len(), MAX_READ_BYTES - 1);
        assert!(truncated);
    }
}
