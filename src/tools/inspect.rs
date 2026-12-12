use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, io};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    topic: Topic,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Topic {
    Os,
    Memory,
    Cpu,
    Disk,
    Uptime,
    Processes,
}

fn number_line(text: &str, key: &str) -> io::Result<u64> {
    text.lines()
        .find_map(|line| line.strip_prefix(key))
        .and_then(|line| line.split_whitespace().next())
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("Missing {key}")))
}

#[cfg(test)]
pub(crate) fn execute(raw: &str) -> io::Result<Value> {
    execute_topic(parse(raw)?)
}

pub(crate) fn parse(raw: &str) -> io::Result<Topic> {
    let args: Args =
        serde_json::from_str(raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    Ok(args.topic)
}

pub(crate) fn execute_topic(topic: Topic) -> io::Result<Value> {
    match topic {
        Topic::Os => {
            let release = fs::read_to_string("/etc/os-release")?;
            let label = release
                .lines()
                .find_map(|line| line.strip_prefix("PRETTY_NAME="))
                .unwrap_or("Linux")
                .trim_matches('"');
            let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")?;
            Ok(json!({"topic":"os","name":label,"kernel":kernel.trim()}))
        }
        Topic::Memory => {
            let info = fs::read_to_string("/proc/meminfo")?;
            let total = number_line(&info, "MemTotal:")? / 1024;
            let available = number_line(&info, "MemAvailable:")? / 1024;
            Ok(
                json!({"topic":"memory","total_mib":total,"available_mib":available,"used_mib":total.saturating_sub(available)}),
            )
        }
        Topic::Cpu => {
            let load = fs::read_to_string("/proc/loadavg")?;
            let fields: Vec<_> = load.split_whitespace().take(3).collect();
            if fields.len() != 3 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid load average",
                ));
            }
            let cores = std::thread::available_parallelism()?.get();
            Ok(
                json!({"topic":"cpu","load_1m":fields[0],"load_5m":fields[1],"load_15m":fields[2],"logical_cpus":cores,"interpretation":"load average is runnable demand, not CPU percent"}),
            )
        }
        Topic::Disk => {
            let path = std::ffi::CString::new("/").unwrap();
            let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
            if unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
                return Err(io::Error::last_os_error());
            }
            let stats = unsafe { stats.assume_init() };
            let size = stats.f_frsize;
            Ok(
                json!({"topic":"disk","mount":"/","total_mib":stats.f_blocks.saturating_mul(size)/1_048_576,"available_mib":stats.f_bavail.saturating_mul(size)/1_048_576,"used_percent":if stats.f_blocks == 0 {0} else {(stats.f_blocks.saturating_sub(stats.f_bfree) as f64 / stats.f_blocks as f64 * 100.0).round() as u64}}),
            )
        }
        Topic::Uptime => {
            let text = fs::read_to_string("/proc/uptime")?;
            let seconds: f64 = text
                .split_whitespace()
                .next()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Missing uptime"))?
                .parse()
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            Ok(json!({"topic":"uptime","seconds":seconds as u64}))
        }
        Topic::Processes => {
            let mut count = 0_u64;
            for entry in fs::read_dir("/proc")? {
                if entry?
                    .file_name()
                    .to_string_lossy()
                    .bytes()
                    .all(|b| b.is_ascii_digit())
                {
                    count += 1;
                }
            }
            Ok(json!({"topic":"processes","count":count,"scope":"visible /proc entries"}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_matches_proc() {
        let result = execute(r#"{"topic":"memory"}"#).unwrap();
        let info = fs::read_to_string("/proc/meminfo").unwrap();
        assert_eq!(
            result["total_mib"],
            number_line(&info, "MemTotal:").unwrap() / 1024
        );
        assert!(execute(r#"{"topic":"other"}"#).is_err());
    }
}
