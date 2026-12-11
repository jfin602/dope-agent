use std::env;
use std::fs;
use std::io;

pub(crate) fn read_text(
    authorized_path: &std::path::Path,
    max_bytes: u64,
) -> std::io::Result<String> {
    let contents = fs::read_to_string(authorized_path)?;

    Ok(contents)
}