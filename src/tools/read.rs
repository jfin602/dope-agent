use serde::Deserialize;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub(crate) fn parse_arguments(raw: &str) -> io::Result<ReadArgs> {
    let args: ReadArgs = serde_json::from_str(raw)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;

    if args.path.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Read path cannot be empty",
        ));
    }

    Ok(args)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadArgs {
    pub(crate) path: String,
}
pub(crate) struct ReadGrant {
    permitted_name: String,
    selected_path: PathBuf,
    file: File,
}

impl ReadGrant {
    pub(crate) fn from_user_selection(path: &Path) -> io::Result<Self> {
        // Get the filename that this grant permits.
        let permitted_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "Invalid selected filename")
            })?
            .to_owned();

        // Inspect the path without following symlinks
        let before = fs::symlink_metadata(path)?;

        if !before.file_type().is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Selected path must be a regular file",
            ));
        }

        // Open the file and inspect the actual file handle.
        let file = File::open(path)?;
        let after = file.metadata()?;

        // Check that the opened file matches the inspected file.
        if !after.is_file() || before.dev() != after.dev() || before.ino() != after.ino() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Selected file changed during authorization",
            ));
        }

        Ok(Self {
            permitted_name,
            selected_path: path.to_path_buf(),
            file,
        })
    }

    #[cfg(test)]
    pub(crate) fn path(&self) -> &Path {
        &self.selected_path
    }

    pub(crate) fn authorize(&self, raw: &str) -> io::Result<String> {
        let args = parse_arguments(raw)?;
        if args.path != self.permitted_name
            && self.selected_path.to_str() != Some(args.path.as_str())
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "File was not authorized",
            ));
        }
        Ok(self.permitted_name.clone())
    }

    pub(crate) fn read_bytes(&mut self, max_bytes: usize) -> io::Result<Vec<u8>> {
        self.file.seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::new();
        (&mut self.file)
            .take((max_bytes + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > max_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Selected image exceeds 4 MiB",
            ));
        }
        Ok(bytes)
    }
}

#[cfg(test)]
pub(crate) fn read_text(
    grant: &mut ReadGrant,
    requested_name: &str,
    max_bytes: u64,
) -> io::Result<String> {
    // 1. Check that the requested file was authorized.
    if requested_name != grant.permitted_name {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "File was not authorized",
        ));
    }

    // 2. Safely calculate max_bytes + 1.
    let read_limit = max_bytes.checked_add(1).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "File size limit is too large")
    })?;

    // 3. Reset the authorized file's reading position.
    grant.file.seek(SeekFrom::Start(0))?;

    // 4. Read at most max_bytes + 1 bytes.
    let mut buffer = Vec::new();

    (&mut grant.file)
        .take(read_limit)
        .read_to_end(&mut buffer)?;

    // 5. Reject files exceeding the maximum size.
    if buffer.len() as u64 > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "File exceeds maximum allowed size",
        ));
    }

    // 6. Convert bytes into UTF-8 text.
    String::from_utf8(buffer).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

pub(crate) fn read_prefix(
    grant: &mut ReadGrant,
    requested_name: &str,
    max_bytes: usize,
) -> io::Result<(String, bool)> {
    if requested_name != grant.permitted_name {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "File was not authorized",
        ));
    }
    grant.file.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    (&mut grant.file)
        .take((max_bytes + 1) as u64)
        .read_to_end(&mut bytes)?;
    let truncated = bytes.len() > max_bytes;
    if truncated {
        bytes.truncate(max_bytes);
    }
    let valid = match std::str::from_utf8(&bytes) {
        Ok(_) => bytes.len(),
        Err(error) if truncated && error.error_len().is_none() => error.valid_up_to(),
        Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidData, error)),
    };
    bytes.truncate(valid);
    let text =
        String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok((text, truncated))
}

#[cfg(test)]
pub(crate) fn execute_read(
    grant: &mut ReadGrant,
    raw_arguments: &str,
    max_bytes: u64,
) -> io::Result<String> {
    let args = parse_arguments(raw_arguments)?;

    read_text(grant, &args.path, max_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn reads_text_file() {
        let path = std::env::temp_dir().join(format!(
            "dope-agent-read-test-{}-{}",
            std::process::id(),
            "success"
        ));

        let mut file = File::create(&path).unwrap();
        file.write_all(b"Hello from Dope Agent!").unwrap();
        drop(file);

        let mut grant = ReadGrant::from_user_selection(&path).unwrap();

        let name = path.file_name().unwrap().to_str().unwrap();

        let result = read_text(&mut grant, name, 1024).unwrap();

        assert_eq!(result, "Hello from Dope Agent!");

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_oversized_file() {
        let path = std::env::temp_dir().join(format!(
            "dope-agent-read-test-{}-{}",
            std::process::id(),
            "oversized"
        ));

        fs::write(&path, "This file is too large").unwrap();

        let mut grant = ReadGrant::from_user_selection(&path).unwrap();

        let name = path.file_name().unwrap().to_str().unwrap();

        let result = read_text(&mut grant, name, 5);

        assert!(result.is_err());

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_unauthorized_file() {
        let path = std::env::temp_dir().join(format!(
            "dope-agent-read-test-{}-authorization",
            std::process::id()
        ));

        fs::write(&path, "Authorized content").unwrap();

        let mut grant = ReadGrant::from_user_selection(&path).unwrap();

        // Request a filename different from the authorized one.
        let result = read_text(&mut grant, "secret.txt", 1024);

        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn parses_read_arguments() {
        let args = parse_arguments(r#"{"path":"README.md"}"#).unwrap();

        assert_eq!(args.path, "README.md");

        assert!(parse_arguments(r#"{"path":""}"#).is_err());

        assert!(parse_arguments(r#"{"path":"README.md","extra":true}"#).is_err());
    }

    #[test]
    fn executes_authorized_read_request() {
        let filename = format!("dope-agent-read-test-{}", std::process::id());
        let path = std::env::temp_dir().join(&filename);
        let mut file = File::create(&path).unwrap();
        file.write_all(b"Hello from Dope Agent!").unwrap();
        drop(file);

        let mut grant = ReadGrant::from_user_selection(&path).unwrap();

        let arguments = format!(r#"{{"path":"{filename}"}}"#);

        assert_eq!(grant.authorize(&arguments).unwrap(), filename);
        let absolute = serde_json::json!({"path": path}).to_string();
        assert_eq!(grant.authorize(&absolute).unwrap(), filename);
        let other_absolute =
            serde_json::json!({"path": path.with_file_name("secret.txt")}).to_string();
        assert_eq!(
            grant.authorize(&other_absolute).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );

        let result = execute_read(&mut grant, &arguments, 1024).unwrap();
        assert_eq!(result, "Hello from Dope Agent!");

        let error = execute_read(&mut grant, r#"{"path":"secret.txt"}"#, 1024).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn bounded_prefix_marks_truncation_at_utf8_boundary() {
        let path = std::env::temp_dir().join(format!("dope-prefix-{}.txt", std::process::id()));
        fs::write(&path, "abc🌍rest").unwrap();
        let mut grant = ReadGrant::from_user_selection(&path).unwrap();
        let (text, truncated) =
            read_prefix(&mut grant, path.file_name().unwrap().to_str().unwrap(), 5).unwrap();
        assert_eq!(text, "abc");
        assert!(truncated);
        fs::remove_file(path).unwrap();
    }
}
