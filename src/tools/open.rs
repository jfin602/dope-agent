use serde::Deserialize;
use std::{
    fs, io,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Destination {
    Url { url: String },
    Application { id: String },
}

pub(crate) fn validate(raw: &str) -> io::Result<(Destination, String)> {
    let destination: Destination =
        serde_json::from_str(raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let summary = match &destination {
        Destination::Url { url } => {
            let parsed = reqwest::Url::parse(url)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
            if url.len() > 2048
                || url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
                || !matches!(parsed.scheme(), "http" | "https")
                || parsed.host_str().is_none()
                || !parsed.username().is_empty()
                || parsed.password().is_some()
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "URL must be a short HTTP(S) URL without credentials",
                ));
            }
            format!("Open website: {url}")
        }
        Destination::Application { id } => {
            if id.len() > 100
                || !id.ends_with(".desktop")
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Invalid application ID",
                ));
            }
            let exists = [
                PathBuf::from("/usr/share/applications"),
                PathBuf::from("/usr/local/share/applications"),
            ]
            .into_iter()
            .chain(
                std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join(".local/share/applications")),
            )
            .any(|dir| fs::symlink_metadata(dir.join(id)).is_ok_and(|m| m.file_type().is_file()));
            if !exists {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "Application is not installed",
                ));
            }
            format!("Open application: {id}")
        }
    };
    Ok((destination, summary))
}

pub(crate) fn execute(destination: &Destination) -> io::Result<String> {
    let mut child = match destination {
        Destination::Url { url } => Command::new("xdg-open").arg(url).spawn()?,
        Destination::Application { id } => Command::new("gtk-launch").arg(id).spawn()?,
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill()?;
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Launcher timed out",
            ));
        }
        thread::sleep(Duration::from_millis(25));
    };
    if !status.success() {
        return Err(io::Error::other(format!("Launcher exited with {status}")));
    }
    Ok("Launch command completed; visibility is not verified".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsafe_targets() {
        assert!(validate(r#"{"kind":"url","url":"javascript:alert(1)"}"#).is_err());
        assert!(validate(r#"{"kind":"url","url":"https://user:pass@example.com"}"#).is_err());
        assert!(validate(r#"{"kind":"application","id":"../../bin/sh"}"#).is_err());
        assert!(validate(r#"{"kind":"url","url":"https://www.rust-lang.org"}"#).is_ok());
    }
}
