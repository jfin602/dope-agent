use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

pub(crate) struct AgentPaths {
    root: PathBuf,
    config: PathBuf,
    memory: PathBuf,
    logs: PathBuf,
}

impl AgentPaths {
    pub(crate) fn new() -> Result<Self, &'static str> {
        let home = env::var_os("HOME").ok_or("HOME environment variable not found")?;
        let root = PathBuf::from(home).join(".config").join("dope-agent");

        Ok(Self {
            config: root.join("config.env"),
            memory: root.join("memory.db"),
            logs: root.join("logs"),
            root,
        })
    }

    pub(crate) fn read_config(&self) -> io::Result<String> {
        fs::read_to_string(&self.config)
            .ok_or_else(Err("config.env not found"));
        
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_agent_paths() {
        let paths = AgentPaths::new().unwrap();
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());

        let dope_root = home.join(".config").join("dope-agent");

        // Main directory exists
        assert_eq!(paths.root, dope_root);
        // config.env exists
        assert_eq!(paths.config, dope_root.join("config.env"));
        // memory.db exists
        assert_eq!(paths.memory, dope_root.join("memory.db"));
        // logs exists
        assert_eq!(paths.logs, dope_root.join("logs"));
    }
}
