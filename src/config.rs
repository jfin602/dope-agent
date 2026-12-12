use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::context::context_budget::ContextBudget;
use crate::memory::MemoryStore;

pub(crate) struct AgentConfig {
    pub(crate) model: String,
    pub(crate) endpoint: String,
    pub(crate) budget: ContextBudget,
    pub(crate) memory_enabled: bool,
    pub(crate) memory: Option<Arc<Mutex<MemoryStore>>>,
}

impl AgentConfig {
    pub(crate) fn load(paths: &AgentPaths) -> io::Result<Self> {
        // Built-in defaults
        let mut model = String::from("qwen3-0.6b");
        let mut endpoint = String::from("http://127.0.0.1:1234/v1/chat/completions");

        let mut max_tokens = 8192;
        let mut output_tokens = 512;
        let mut headroom_tokens = 512;
        let mut memory_enabled = false;

        // A missing file uses defaults.
        // Other filesystem errors are propagated.
        let contents = match paths.read_config() {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error),
        };

        for (index, line) in contents.lines().enumerate() {
            let line = line.trim();

            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            let (key, value) = line.split_once('=').ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("Invalid config line {}", index + 1),
                )
            })?;

            let key = key.trim();
            let value = value.trim();

            if value.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{key} cannot be empty"),
                ));
            }

            match key {
                "DOPE_AGENT_MODEL" => {
                    model = value.to_string();
                }

                "DOPE_AGENT_ENDPOINT" => {
                    endpoint = value.to_string();
                }

                "DOPE_CONTEXT_TOKENS" => {
                    max_tokens = parse_tokens(key, value)?;
                }

                "DOPE_OUTPUT_TOKENS" => {
                    output_tokens = parse_tokens(key, value)?;
                }

                "DOPE_HEADROOM_TOKENS" => {
                    headroom_tokens = parse_tokens(key, value)?;
                }

                "DOPE_MEMORY_ENABLED" => {
                    memory_enabled = match value {
                        "true" => true,
                        "false" => false,
                        _ => {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "DOPE_MEMORY_ENABLED must be true or false",
                            ));
                        }
                    };
                }

                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Unknown config setting: {key}"),
                    ));
                }
            }
        }

        let url = reqwest::Url::parse(&endpoint)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid endpoint URL"))?;

        if url.scheme() != "http"
            || !matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Endpoint must be a local HTTP URL without credentials",
            ));
        }

        let budget = ContextBudget::new(max_tokens, output_tokens, headroom_tokens);

        let available = budget
            .available_input()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

        if available == 0 || output_tokens == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Context budget must reserve input and output capacity",
            ));
        }

        Ok(Self {
            model,
            endpoint,
            budget,
            memory_enabled,
            memory: None,
        })
    }
}

fn parse_tokens(key: &str, value: &str) -> io::Result<usize> {
    value.parse::<usize>().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{key} must be a valid number"),
        )
    })
}

pub(crate) struct AgentPaths {
    root: PathBuf,
    config: PathBuf,
    memory: PathBuf,
    #[allow(dead_code)]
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
    }

    pub(crate) fn memory_dir(&self) -> &Path {
        &self.root
    }

    pub(crate) fn memory_db(&self) -> &Path {
        &self.memory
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

    #[test]
    fn reads_config_file() {
        let mut paths = AgentPaths::new().unwrap();

        let test_file =
            std::env::temp_dir().join(format!("dope-agent-config-test-{}.env", std::process::id()));

        fs::write(&test_file, "DOPE_AGENT_MODEL=test-model").unwrap();

        paths.config = test_file.clone();

        let contents = paths.read_config().unwrap();
        // Match contents
        assert_eq!(contents, "DOPE_AGENT_MODEL=test-model");

        fs::remove_file(&test_file).unwrap();
    }

    #[test]
    fn missing_config_returns_error() {
        let mut paths = AgentPaths::new().unwrap();

        let fake_path = PathBuf::from("/fake/path/69");

        paths.config = fake_path;

        let result = paths.read_config();

        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn memory_requires_explicit_true_setting() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = AgentPaths::new().unwrap();
        paths.config = dir.path().join("config.env");
        paths.memory = dir.path().join("memory.db");
        assert!(!AgentConfig::load(&paths).unwrap().memory_enabled);
        for (value, expected) in [("false", false), ("true", true)] {
            fs::write(&paths.config, format!("DOPE_MEMORY_ENABLED={value}\n")).unwrap();
            let config = AgentConfig::load(&paths).unwrap();
            assert_eq!(config.memory_enabled, expected);
            assert!(config.memory.is_none());
            assert!(!paths.memory_db().exists());
        }
        fs::write(&paths.config, "DOPE_MEMORY_ENABLED=yes\n").unwrap();
        assert!(AgentConfig::load(&paths).is_err());
    }

    #[test]
    fn enabled_store_creates_only_the_isolated_private_agent_home() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let config_parent = dir.path().join(".config");
        fs::create_dir(&config_parent).unwrap();
        fs::set_permissions(&config_parent, fs::Permissions::from_mode(0o700)).unwrap();
        let mut paths = AgentPaths::new().unwrap();
        paths.root = config_parent.join("dope-agent");
        paths.memory = paths.root.join("memory.db");
        assert!(!paths.root.exists());
        let _store = MemoryStore::open_for_paths(&paths).unwrap();
        assert_eq!(
            fs::metadata(&paths.root).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&paths.memory).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!paths.root.join("logs").exists());
    }
}
