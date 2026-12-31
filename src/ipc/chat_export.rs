//! Atomic, no-overwrite owner export. Every directory component is opened
//! without following links; the final file appears only after a full sync.

use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path};

pub(super) fn save_markdown(path: &Path, markdown: &str) -> io::Result<()> {
    save_markdown_steps(path, markdown, || Ok(()))
}

fn save_markdown_steps(
    path: &Path,
    markdown: &str,
    before_publish: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    if !path.is_absolute() || path.as_os_str().len() > 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose an absolute Markdown destination under 1024 bytes",
        ));
    }
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Missing export filename"))?;
    if !name.to_string_lossy().ends_with(".md") || name.as_bytes().len() > 255 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Export filename must end in .md",
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Missing export directory"))?;
    let mut directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open("/")?;
    for component in parent.components() {
        match component {
            Component::RootDir => {}
            Component::Normal(part) => {
                let part = CString::new(part.as_bytes())?;
                let fd = unsafe {
                    libc::openat(
                        directory.as_raw_fd(),
                        part.as_ptr(),
                        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                    )
                };
                if fd < 0 {
                    return Err(io::Error::last_os_error());
                }
                // SAFETY: openat returned a new owned descriptor.
                directory = unsafe { File::from_raw_fd(fd) };
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Export path cannot contain dot or parent components",
                ));
            }
        }
    }
    let target = CString::new(name.as_bytes())?;
    let mut random = [0_u8; 16];
    use std::io::Read;
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let temporary = CString::new(format!(".dope-agent-export-{suffix}.tmp"))?;
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            temporary.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            0o600,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    struct RemoveTemp<'a> {
        directory: &'a File,
        name: &'a CString,
        armed: bool,
    }
    impl Drop for RemoveTemp<'_> {
        fn drop(&mut self) {
            if self.armed {
                unsafe {
                    libc::unlinkat(self.directory.as_raw_fd(), self.name.as_ptr(), 0);
                }
            }
        }
    }
    let mut cleanup = RemoveTemp {
        directory: &directory,
        name: &temporary,
        armed: true,
    };
    // SAFETY: openat returned a new owned descriptor for our temporary file.
    let mut file = unsafe { File::from_raw_fd(fd) };
    file.write_all(markdown.as_bytes())?;
    file.sync_all()?;
    drop(file);
    before_publish()?;
    let result = unsafe {
        libc::renameat2(
            directory.as_raw_fd(),
            temporary.as_ptr(),
            directory.as_raw_fd(),
            target.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    cleanup.armed = false;
    directory.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn export_save_is_private_atomic_and_refuses_existing_or_linked_targets() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("safe");
        fs::create_dir(&folder).unwrap();
        let destination = folder.join("chat.md");
        assert!(
            save_markdown_steps(&destination, "complete", || Err(io::Error::other(
                "interrupted"
            )))
            .is_err()
        );
        assert!(!destination.exists());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        save_markdown(&destination, "complete").unwrap();
        assert_eq!(fs::read_to_string(&destination).unwrap(), "complete");
        assert_eq!(
            fs::metadata(&destination).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(save_markdown(&destination, "replacement").is_err());
        assert_eq!(fs::read_to_string(&destination).unwrap(), "complete");
        let linked_file = folder.join("linked.md");
        symlink(&destination, &linked_file).unwrap();
        assert!(save_markdown(&linked_file, "replacement").is_err());
        let linked_dir = root.path().join("linked-dir");
        symlink(&folder, &linked_dir).unwrap();
        assert!(save_markdown(&linked_dir.join("new.md"), "bad").is_err());
        assert!(save_markdown(&folder, "bad").is_err());
    }
}
