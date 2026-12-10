use std::path::{Path, PathBuf};

const HOME

pub(crate) struct AgentPaths {
    root: PathBuf,
    config: PathBuf,
    memory: PathBuf,
    logs: PathBuf
}

impl AgentPaths {
    pub(crate) fn new() -> Result<Self, &'static str> {
        let home = env::var_os("HOME")
            .ok_or("HOME environment variable not found")?;

        let root = PathBuf::from(home)
            .join(".config")
            .join("dope-agent");

        Ok(Self {
            config: root.join("config.env"),
            memory: root.join("memory.db"),
            logs: root.join("logs"),
            root,
        })
    }
}