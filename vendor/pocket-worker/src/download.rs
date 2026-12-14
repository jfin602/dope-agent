//! Private worker: every model and voice path must be a local package path.
use anyhow::{Result, bail};
use std::path::PathBuf;

pub fn download_if_necessary(path: &str) -> Result<PathBuf> {
    if path.contains("://") || path.starts_with('/') || path.contains("..") {
        bail!("Pocket worker rejects remote or escaping asset paths");
    }
    Ok(PathBuf::from(path))
}
