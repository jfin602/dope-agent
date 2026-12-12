use serde::Deserialize;
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

const MAX_WRITE_BYTES: usize = 2048;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    content: String,
}

pub(crate) struct Proposal {
    pub(crate) path: PathBuf,
    pub(crate) content: String,
    pub(crate) existing: Option<(u64, u64)>,
}

pub(crate) fn prepare(selected: &Path, raw: &str) -> io::Result<(Proposal, String)> {
    let args: Args =
        serde_json::from_str(raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    if args.content.len() > MAX_WRITE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Write content exceeds 2048 bytes",
        ));
    }
    let name = selected
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid write filename"))?;
    if !name.ends_with(".txt") && !name.ends_with(".md") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Write destination must be .txt or .md",
        ));
    }
    let parent =
        fs::canonicalize(selected.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "Missing parent directory")
        })?)?;
    let path = parent.join(name);
    if path.as_os_str().len() > 512 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Write destination path is too long",
        ));
    }
    let existing = match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_file() => Some((meta.dev(), meta.ino())),
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Destination is not a regular file",
            ));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let verb = if existing.is_some() {
        "Overwrite"
    } else {
        "Create"
    };
    let summary = format!(
        "{verb} text file: {}\nExisting file: {}\nContent preview ({} bytes):\n{}",
        path.display(),
        existing.is_some(),
        args.content.len(),
        args.content
    );
    Ok((
        Proposal {
            path,
            content: args.content,
            existing,
        },
        summary,
    ))
}

pub(crate) fn execute(proposal: Proposal) -> io::Result<String> {
    let mut random = [0_u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let temp_path = proposal
        .path
        .with_file_name(format!(".dope-agent-{suffix}.tmp"));
    struct RemoveTemp(PathBuf);
    impl Drop for RemoveTemp {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let mut temp = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp_path)?;
    let _cleanup = RemoveTemp(temp_path.clone());
    temp.write_all(proposal.content.as_bytes())?;
    temp.sync_all()?;
    drop(temp);
    match proposal.existing {
        None => {
            let from = CString::new(temp_path.as_os_str().as_bytes())?;
            let to = CString::new(proposal.path.as_os_str().as_bytes())?;
            if unsafe {
                libc::renameat2(
                    libc::AT_FDCWD,
                    from.as_ptr(),
                    libc::AT_FDCWD,
                    to.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            } != 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Some((dev, ino)) => {
            let current = fs::symlink_metadata(&proposal.path)?;
            if !current.file_type().is_file() || (current.dev(), current.ino()) != (dev, ino) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Destination changed",
                ));
            }
            // shortcut: same-user concurrent replacement between this check and rename is not an atomic inode compare-and-swap.
            fs::rename(&temp_path, &proposal.path)?;
        }
    }
    Ok(format!(
        "Wrote {} bytes to {}",
        proposal.content.len(),
        proposal.path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_selected_regular_text_destination() {
        let dir = std::env::temp_dir().join(format!("dope-write-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("note.txt");
        let (proposal, _) = prepare(&path, r#"{"content":"hello"}"#).unwrap();
        execute(proposal).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "hello");
        let (proposal, summary) = prepare(&path, r#"{"content":"replacement"}"#).unwrap();
        assert!(summary.starts_with("Overwrite text file"));
        execute(proposal).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "replacement");
        let (proposal, _) = prepare(&path, r#"{"content":"changed"}"#).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(execute(proposal).is_err());
        assert!(!path.exists());
        std::os::unix::fs::symlink("/etc/passwd", &path).unwrap();
        assert!(prepare(&path, r#"{"content":"unsafe"}"#).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
