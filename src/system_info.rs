use std::fs;
use std::io;

pub struct MemoryInfo {
    pub total_kib: u64,
    pub available_kib: u64,
}

pub fn read_memory() -> io::Result<MemoryInfo> {
    let contents = fs::read_to_string("/proc/meminfo")?;

    let total = read_field(&contents, "MemTotal:")?;
    let available = read_field(&contents, "MemAvailable:")?;

    Ok(MemoryInfo {
        total_kib: total,
        available_kib: available,
    })
}

fn read_field(contents: &str, field: &str) -> io::Result<u64> {
    for line in contents.lines() {
        if let Some(value) = line.strip_prefix(field) {
            let number = value
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok());

            if let Some(number) = number {
                return Ok(number);
            }
        }
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!("Missing or invalid field: {field}"),
    ))
}
