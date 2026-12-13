use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::context::agent_context::AgentContext;
use crate::context::context_budget::ContextBudget;
use crate::memory::MemoryStore;
use crate::voice::{VoiceConfig, VoiceSettings};

pub(crate) struct AgentConfig {
    pub(crate) model: String,
    pub(crate) endpoint: String,
    pub(crate) stream_reasoning_effort: Option<String>,
    pub(crate) budget: ContextBudget,
    pub(crate) memory_enabled: bool,
    pub(crate) memory: Option<Arc<Mutex<MemoryStore>>>,
    pub(crate) memory_path: PathBuf,
    pub(crate) conversation: Arc<Mutex<AgentContext>>,
    pub(crate) voice: VoiceConfig,
}

impl AgentConfig {
    pub(crate) fn load(paths: &AgentPaths) -> io::Result<Self> {
        // Built-in defaults
        let mut model = String::from("qwen3-0.6b");
        let mut endpoint = String::from("http://127.0.0.1:1234/v1/chat/completions");
        let mut stream_reasoning_effort = None;

        let mut max_tokens = 8192;
        let mut output_tokens = 512;
        let mut headroom_tokens = 512;
        let mut memory_enabled = false;
        let mut voice = VoiceSettings::default();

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

                "DOPE_STREAM_REASONING_EFFORT" => {
                    stream_reasoning_effort = match value {
                        "default" => None,
                        "none" => Some("none".to_owned()),
                        _ => {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "DOPE_STREAM_REASONING_EFFORT must be default or none",
                            ));
                        }
                    };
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

                "DOPE_VOICE_ENABLED" => voice.enabled = parse_bool(key, value)?,
                "DOPE_VOICE_MODE" => voice.mode = value.to_owned(),
                "DOPE_STT_PROVIDER" => voice.stt_provider = Some(value.to_owned()),
                "DOPE_STT_MODEL" => voice.stt_model = Some(value.to_owned()),
                "DOPE_STT_DEVICE" => voice.stt_device = Some(value.to_owned()),
                "DOPE_STT_ENDPOINT" => voice.stt_endpoint = Some(value.to_owned()),
                "DOPE_TTS_PROVIDER" => voice.tts_provider = Some(value.to_owned()),
                "DOPE_TTS_MODEL" => voice.tts_model = Some(value.to_owned()),
                "DOPE_TTS_DEVICE" => voice.tts_device = Some(value.to_owned()),
                "DOPE_TTS_ENDPOINT" => voice.tts_endpoint = Some(value.to_owned()),
                "DOPE_TTS_VOICE" => voice.tts_voice = Some(value.to_owned()),
                "DOPE_TTS_SPEED" => {
                    voice.tts_speed = Some(value.parse().map_err(|_| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            "DOPE_TTS_SPEED must be a number",
                        )
                    })?)
                }
                "DOPE_AUDIO_INPUT" => voice.audio_input = value.to_owned(),
                "DOPE_AUDIO_OUTPUT" => voice.audio_output = value.to_owned(),
                "DOPE_VOICE_HOTKEY" => voice.hotkey = Some(value.to_owned()),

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
            stream_reasoning_effort,
            budget,
            memory_enabled,
            memory: None,
            memory_path: paths.memory_db().to_path_buf(),
            conversation: Arc::new(Mutex::new(AgentContext::new())),
            voice: VoiceConfig::try_from(voice)?,
        })
    }

    /// Restore a fresh working window once, before the daemon accepts requests.
    pub(crate) fn start_memory(&mut self, paths: &AgentPaths) -> io::Result<()> {
        if !self.memory_enabled {
            return Ok(());
        }
        if self.memory.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Memory was already started",
            ));
        }
        let store = MemoryStore::open_for_paths(paths)?;
        let context = AgentContext::from_stored(store.recent_exchanges()?);
        self.conversation = Arc::new(Mutex::new(context));
        self.memory = Some(Arc::new(Mutex::new(store)));
        Ok(())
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

fn parse_bool(key: &str, value: &str) -> io::Result<bool> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{key} must be true or false"),
        )),
    }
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
    use std::os::unix::fs::PermissionsExt;

    fn isolated_paths() -> (tempfile::TempDir, AgentPaths) {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join(".config");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        let root = parent.join("dope-agent");
        let paths = AgentPaths {
            config: root.join("config.env"),
            memory: root.join("memory.db"),
            logs: root.join("logs"),
            root,
        };
        (dir, paths)
    }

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
    fn voice_defaults_off_and_rejects_unsafe_or_incomplete_settings() {
        let (_dir, paths) = isolated_paths();
        assert!(
            AgentConfig::load(&paths)
                .unwrap()
                .voice
                .capability_report()
                .contains("disabled")
        );
        fs::create_dir_all(&paths.root).unwrap();
        fs::write(&paths.config, "DOPE_VOICE_ENABLED=true\n").unwrap();
        assert!(AgentConfig::load(&paths).is_err());
        let valid = concat!(
            "DOPE_VOICE_ENABLED=true\n",
            "DOPE_VOICE_MODE=push-to-talk\n",
            "DOPE_STT_PROVIDER=voice-lab\n",
            "DOPE_STT_MODEL=Moonshine English Small Streaming\n",
            "DOPE_STT_DEVICE=cpu\n",
            "DOPE_STT_ENDPOINT=http://127.0.0.1:8765/api/transcribe\n",
            "DOPE_TTS_PROVIDER=voice-lab\n",
            "DOPE_TTS_MODEL=english_18m_2026-10\n",
            "DOPE_TTS_DEVICE=cpu\n",
            "DOPE_TTS_ENDPOINT=http://127.0.0.1:8765/api/tts\n",
            "DOPE_TTS_VOICE=alba\n",
            "DOPE_TTS_SPEED=1.0\n",
        );
        fs::write(&paths.config, valid).unwrap();
        assert!(
            AgentConfig::load(&paths)
                .unwrap()
                .voice
                .capability_report()
                .contains("Loaded identities and devices are unverified")
        );
        fs::write(
            &paths.config,
            valid.replace("127.0.0.1:8765/api/tts", "example.com:8765/api/tts"),
        )
        .unwrap();
        assert!(AgentConfig::load(&paths).is_err());
    }

    #[test]
    fn stream_reasoning_setting_is_explicit_and_bounded() {
        let (_dir, paths) = isolated_paths();
        assert!(
            AgentConfig::load(&paths)
                .unwrap()
                .stream_reasoning_effort
                .is_none()
        );
        fs::create_dir_all(&paths.root).unwrap();
        fs::write(&paths.config, "DOPE_STREAM_REASONING_EFFORT=none\n").unwrap();
        assert_eq!(
            AgentConfig::load(&paths)
                .unwrap()
                .stream_reasoning_effort
                .as_deref(),
            Some("none")
        );
        fs::write(&paths.config, "DOPE_STREAM_REASONING_EFFORT=high\n").unwrap();
        assert!(AgentConfig::load(&paths).is_err());
    }

    #[test]
    fn optional_voice_hotkey_is_loaded_without_enabling_voice() {
        let (_dir, paths) = isolated_paths();
        fs::create_dir_all(&paths.root).unwrap();
        fs::write(&paths.config, "DOPE_VOICE_HOTKEY=Super+Shift+keycode:74\n").unwrap();
        let config = AgentConfig::load(&paths).unwrap();
        assert!(!config.voice.enabled());
        assert_eq!(config.voice.hotkey().unwrap().keycode, 74);
        fs::write(&paths.config, "DOPE_VOICE_HOTKEY=keycode:2\n").unwrap();
        assert!(AgentConfig::load(&paths).is_err());
    }

    #[test]
    fn enabled_store_creates_only_the_isolated_private_agent_home() {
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

    #[test]
    fn startup_restores_newest_five_pairs_once_with_tool_markers() {
        let (_dir, paths) = isolated_paths();
        let mut store = MemoryStore::open_for_paths(&paths).unwrap();
        for n in 1..=7 {
            let answer = if n == 5 {
                "OLD_MARKER".to_string()
            } else {
                format!("answer {n}")
            };
            store
                .save_exchange(&format!("turn {n}"), &answer, n == 5)
                .unwrap();
        }
        drop(store);
        fs::write(&paths.config, "DOPE_MEMORY_ENABLED=true\n").unwrap();

        for _ in 0..2 {
            let mut settings = AgentConfig::load(&paths).unwrap();
            settings.start_memory(&paths).unwrap();
            let prompt = settings
                .conversation
                .lock()
                .unwrap()
                .build_prompt("latest request", &settings.budget)
                .unwrap();
            let values = serde_json::to_value(prompt).unwrap();
            let messages = values.as_array().unwrap();
            assert_eq!(messages.len(), 12);
            assert_eq!(messages[0]["role"], "system");
            assert_eq!(messages.iter().filter(|m| m["role"] == "system").count(), 1);
            assert_eq!(
                messages[1..]
                    .iter()
                    .map(|message| message["content"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                [
                    "turn 3",
                    "answer 3",
                    "turn 4",
                    "answer 4",
                    "turn 5",
                    "OLD_MARKER",
                    "turn 6",
                    "answer 6",
                    "turn 7",
                    "answer 7",
                    "latest request",
                ]
            );
            assert!(!values.to_string().contains("turn 1"));
            assert!(!values.to_string().contains("turn 2"));
            assert!(values.to_string().contains("OLD_MARKER"));
            let tool_prompt = settings
                .conversation
                .lock()
                .unwrap()
                .build_tool_prompt("next action", &settings.budget)
                .unwrap();
            let tool_text = serde_json::to_string(&tool_prompt).unwrap();
            assert!(!tool_text.contains("OLD_MARKER"));
            assert!(!tool_text.contains("turn 5"));
            assert!(tool_text.contains("turn 6"));
            assert!(tool_text.contains("answer 6"));
            assert_eq!(
                settings.start_memory(&paths).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
        }
    }

    #[test]
    fn disabled_empty_and_corrupt_startup_are_distinct() {
        let (_dir, paths) = isolated_paths();
        let mut disabled = AgentConfig::load(&paths).unwrap();
        disabled.start_memory(&paths).unwrap();
        assert!(!paths.root.exists());
        assert!(disabled.memory.is_none());

        let store = MemoryStore::open_for_paths(&paths).unwrap();
        drop(store);
        fs::write(&paths.config, "DOPE_MEMORY_ENABLED=true\n").unwrap();
        let mut empty = AgentConfig::load(&paths).unwrap();
        empty.start_memory(&paths).unwrap();
        assert_eq!(
            empty
                .conversation
                .lock()
                .unwrap()
                .build_prompt("latest", &empty.budget)
                .unwrap()
                .len(),
            2
        );
        drop(empty);

        fs::write(paths.memory_db(), "corrupt database").unwrap();
        let mut corrupt = AgentConfig::load(&paths).unwrap();
        assert!(corrupt.start_memory(&paths).is_err());
        assert!(corrupt.memory.is_none());
    }

    #[test]
    fn oversized_old_exchange_is_dropped_from_prompt_without_truncating_latest() {
        let (_dir, paths) = isolated_paths();
        drop(MemoryStore::open_for_paths(&paths).unwrap());
        let connection = rusqlite::Connection::open(paths.memory_db()).unwrap();
        connection
            .execute(
                "INSERT INTO exchanges (user_message, final_answer, tool_backed) VALUES (?1, ?2, 0)",
                ("old oversized", "OLD_MARKER".repeat(5000)),
            )
            .unwrap();
        drop(connection);
        let mut store = MemoryStore::open_for_paths(&paths).unwrap();
        store
            .save_exchange("recent fact", "known answer", false)
            .unwrap();
        drop(store);
        fs::write(&paths.config, "DOPE_MEMORY_ENABLED=true\n").unwrap();
        let mut settings = AgentConfig::load(&paths).unwrap();
        settings.start_memory(&paths).unwrap();
        let latest = "latest request stays complete 🌍";
        let prompt = settings
            .conversation
            .lock()
            .unwrap()
            .build_prompt(latest, &ContextBudget::new(1024, 0, 0))
            .unwrap();
        let text = serde_json::to_string(&prompt).unwrap();
        assert!(text.contains("recent fact"));
        assert!(!text.contains("OLD_MARKER"));
        assert_eq!(
            serde_json::to_value(prompt)
                .unwrap()
                .as_array()
                .unwrap()
                .last()
                .unwrap()["content"],
            latest
        );
    }
}
