use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::context::context_budget::ContextBudget;
use crate::context::engine::ContextEngine;
use crate::inference::coordinator::ReasoningCoordinator;
use crate::observation::ObservationPolicy;
use crate::projects::selection::{BrainRouter, RootGrant, TerminalGrant};
use crate::protocol::ChatRef;
use crate::screen_capture::{ScreenSource, X11Source};
use crate::voice::{VoiceConfig, VoiceSettings};

#[derive(Clone)]
pub(crate) struct AgentConfig {
    pub(crate) model: String,
    pub(crate) endpoint: String,
    pub(crate) stream_reasoning_effort: Option<String>,
    pub(crate) budget: ContextBudget,
    pub(crate) memory_enabled: bool,
    /// Session-only full-display permission. The desktop can change it
    /// without restarting and losing the selected project grant.
    pub(crate) screen_monitor_enabled: Arc<AtomicBool>,
    /// Seconds between full-display samples; a running question skips a sample.
    pub(crate) screen_capture_interval_secs: u32,
    /// Seconds between idle context compaction attempts.
    pub(crate) context_compaction_interval_secs: u32,
    /// Exact configured store path for explicit dormant inspection/deletion.
    pub(crate) memory_path: PathBuf,
    pub(crate) engine: Arc<Mutex<ContextEngine>>,
    /// Frozen by IPC admission. Direct fixture calls use the engine's active
    /// chat; private turns keep their separate transient engine.
    pub(crate) admitted_chat: Option<ChatRef>,
    /// Client retry identity for the currently admitted normal turn.
    pub(crate) admitted_turn_key: Option<String>,
    pub(crate) admitted_references: Vec<crate::protocol::ChatTurnRef>,
    /// One RAM-only private conversation captured by IPC admission.
    pub(crate) private_engine: Option<Arc<Mutex<ContextEngine>>>,
    pub(crate) brains: Arc<BrainRouter>,
    /// Frozen per-request project read grant; None in General mode.
    pub(crate) workspace_grant: Option<Arc<RootGrant>>,
    /// Ephemeral diagnostic capability frozen at request admission.
    pub(crate) terminal_grant: Option<Arc<TerminalGrant>>,
    /// Serializes streamed answer delivery with active-store delete-all.
    pub(crate) emission_fence: Arc<Mutex<()>>,
    pub(crate) reasoning: Arc<ReasoningCoordinator>,
    pub(crate) observation: Arc<Mutex<ObservationPolicy>>,
    pub(crate) screen_source: Arc<dyn ScreenSource>,
    pub(crate) context_started: bool,
    pub(crate) voice: VoiceConfig,
}

impl AgentConfig {
    pub(crate) fn load(paths: &AgentPaths) -> io::Result<Self> {
        let contents = match paths.read_config() {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error),
        };
        Self::parse_text(paths, &contents)
    }

    fn parse_text(paths: &AgentPaths, contents: &str) -> io::Result<Self> {
        // Built-in defaults
        let mut model = String::from("qwen3-0.6b");
        let mut endpoint = String::from("http://127.0.0.1:1234/v1/chat/completions");
        let mut stream_reasoning_effort = None;

        let mut max_tokens = 8192;
        let mut output_tokens = 512;
        let mut headroom_tokens = 512;
        let mut memory_enabled = true;
        let mut transcript_turn_limit = 500_i64;
        let mut screen_capture_interval_secs = 15;
        let mut context_compaction_interval_secs = 300;
        let mut voice = VoiceSettings::default();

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
                "DOPE_TRANSCRIPT_TURN_LIMIT" => {
                    transcript_turn_limit = value.parse::<i64>().map_err(|_| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            "DOPE_TRANSCRIPT_TURN_LIMIT must be a whole number",
                        )
                    })?;
                    if !(10..=500).contains(&transcript_turn_limit) {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "DOPE_TRANSCRIPT_TURN_LIMIT must be between 10 and 500",
                        ));
                    }
                }
                "DOPE_SCREEN_MONITOR_ENABLED" => {
                    // Accept older profiles, but a saved value cannot grant
                    // screen capture after a daemon restart.
                    parse_bool(key, value)?;
                }
                "DOPE_SCREEN_CAPTURE_INTERVAL_SECS" => {
                    screen_capture_interval_secs = parse_interval(key, value, 2, 3600)?;
                }
                "DOPE_CONTEXT_COMPACTION_INTERVAL_SECS" => {
                    context_compaction_interval_secs = parse_interval(key, value, 60, 86400)?;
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

        let engine = Arc::new(Mutex::new(ContextEngine::transient()?));
        let brains = BrainRouter::new(Arc::clone(&engine))?;
        brains.configure_transcript_turn_limit(transcript_turn_limit)?;
        Ok(Self {
            model,
            endpoint,
            stream_reasoning_effort,
            budget,
            memory_enabled,
            screen_monitor_enabled: Arc::new(AtomicBool::new(false)),
            screen_capture_interval_secs,
            context_compaction_interval_secs,
            memory_path: paths.memory_db().to_path_buf(),
            emission_fence: Arc::new(Mutex::new(())),
            engine,
            admitted_chat: None,
            admitted_turn_key: None,
            admitted_references: Vec::new(),
            private_engine: None,
            brains,
            workspace_grant: None,
            terminal_grant: None,
            reasoning: Arc::new(ReasoningCoordinator::new()),
            observation: Arc::new(Mutex::new(ObservationPolicy::new()?)),
            screen_source: Arc::new(X11Source),
            context_started: false,
            voice: VoiceConfig::try_from(voice)?,
        })
    }

    /// Select the one context authority before the daemon accepts requests.
    pub(crate) fn start_memory(&mut self, paths: &AgentPaths) -> io::Result<()> {
        if self.context_started {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Context engine was already started",
            ));
        }
        if self.memory_enabled {
            self.engine = Arc::new(Mutex::new(ContextEngine::open_for_paths(paths)?));
            self.brains.set_general(Arc::clone(&self.engine))?;
        }
        self.context_started = true;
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

fn parse_interval(key: &str, value: &str, minimum: u32, maximum: u32) -> io::Result<u32> {
    let seconds = value.parse::<u32>().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{key} must be whole seconds"),
        )
    })?;
    if !(minimum..=maximum).contains(&seconds) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{key} must be between {minimum} and {maximum} seconds"),
        ));
    }
    Ok(seconds)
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

/// Values the desktop can edit. The fixed speech identities remain explicit in the saved file.
#[derive(Debug)]
pub(crate) struct SettingsDraft {
    pub model: String,
    pub endpoint: String,
    pub reasoning: String,
    pub context_tokens: String,
    pub output_tokens: String,
    pub headroom_tokens: String,
    pub memory_enabled: bool,
    pub screen_capture_interval_secs: String,
    pub context_compaction_interval_secs: String,
    pub voice_enabled: bool,
    pub speech_source: String,
    pub audio_input: String,
    pub audio_output: String,
    pub stt_endpoint: String,
    pub tts_endpoint: String,
    pub tts_voice: String,
    pub voice_hotkey: String,
}

impl SettingsDraft {
    pub(crate) fn load(paths: &AgentPaths) -> io::Result<(Self, String)> {
        let original = read_private_config(paths)?;
        let value = |key, default| setting_value(&original, key).unwrap_or(default).to_owned();
        Ok((
            Self {
                model: value("DOPE_AGENT_MODEL", "qwen3-0.6b"),
                endpoint: value(
                    "DOPE_AGENT_ENDPOINT",
                    "http://127.0.0.1:1234/v1/chat/completions",
                ),
                reasoning: value("DOPE_STREAM_REASONING_EFFORT", "default"),
                context_tokens: value("DOPE_CONTEXT_TOKENS", "8192"),
                output_tokens: value("DOPE_OUTPUT_TOKENS", "512"),
                headroom_tokens: value("DOPE_HEADROOM_TOKENS", "512"),
                memory_enabled: value("DOPE_MEMORY_ENABLED", "true") == "true",
                screen_capture_interval_secs: value("DOPE_SCREEN_CAPTURE_INTERVAL_SECS", "15"),
                context_compaction_interval_secs: value(
                    "DOPE_CONTEXT_COMPACTION_INTERVAL_SECS",
                    "300",
                ),
                voice_enabled: value("DOPE_VOICE_ENABLED", "false") == "true",
                speech_source: match (
                    value("DOPE_STT_PROVIDER", "voice-lab").as_str(),
                    value("DOPE_TTS_PROVIDER", "voice-lab").as_str(),
                ) {
                    ("moonshine-native", "pocket-native") => "Bundled Balanced",
                    ("voice-lab", "voice-lab") => "External Voice Lab",
                    _ => "Mixed (preserve)",
                }
                .to_owned(),
                audio_input: value("DOPE_AUDIO_INPUT", "default"),
                audio_output: value("DOPE_AUDIO_OUTPUT", "default"),
                stt_endpoint: value("DOPE_STT_ENDPOINT", "http://127.0.0.1:8765/api/transcribe"),
                tts_endpoint: value("DOPE_TTS_ENDPOINT", "http://127.0.0.1:8765/api/tts"),
                tts_voice: value("DOPE_TTS_VOICE", "alba"),
                voice_hotkey: value("DOPE_VOICE_HOTKEY", "off"),
            },
            original,
        ))
    }

    pub(crate) fn save(&self, paths: &AgentPaths, original: &str) -> io::Result<String> {
        let (stt_provider, tts_provider) = match self.speech_source.as_str() {
            "Bundled Balanced" => ("moonshine-native", "pocket-native"),
            "External Voice Lab" => ("voice-lab", "voice-lab"),
            "Mixed (preserve)" => (
                setting_value(original, "DOPE_STT_PROVIDER").unwrap_or("voice-lab"),
                setting_value(original, "DOPE_TTS_PROVIDER").unwrap_or("voice-lab"),
            ),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Choose a speech source",
                ));
            }
        };
        let settings = [
            ("DOPE_AGENT_MODEL", self.model.clone()),
            ("DOPE_AGENT_ENDPOINT", self.endpoint.clone()),
            ("DOPE_STREAM_REASONING_EFFORT", self.reasoning.clone()),
            ("DOPE_CONTEXT_TOKENS", self.context_tokens.clone()),
            ("DOPE_OUTPUT_TOKENS", self.output_tokens.clone()),
            ("DOPE_HEADROOM_TOKENS", self.headroom_tokens.clone()),
            ("DOPE_MEMORY_ENABLED", self.memory_enabled.to_string()),
            // A Settings save restarts the daemon. Normalize legacy saved
            // consent to off; the main-window checkbox is session scoped.
            ("DOPE_SCREEN_MONITOR_ENABLED", "false".into()),
            (
                "DOPE_SCREEN_CAPTURE_INTERVAL_SECS",
                self.screen_capture_interval_secs.clone(),
            ),
            (
                "DOPE_CONTEXT_COMPACTION_INTERVAL_SECS",
                self.context_compaction_interval_secs.clone(),
            ),
            ("DOPE_VOICE_ENABLED", self.voice_enabled.to_string()),
            ("DOPE_VOICE_MODE", "push-to-talk".into()),
            ("DOPE_STT_PROVIDER", stt_provider.into()),
            ("DOPE_STT_MODEL", "Moonshine English Small Streaming".into()),
            ("DOPE_STT_DEVICE", "cpu".into()),
            ("DOPE_STT_ENDPOINT", self.stt_endpoint.clone()),
            ("DOPE_TTS_PROVIDER", tts_provider.into()),
            ("DOPE_TTS_MODEL", "english_18m_2026-10".into()),
            ("DOPE_TTS_DEVICE", "cpu".into()),
            ("DOPE_TTS_ENDPOINT", self.tts_endpoint.clone()),
            ("DOPE_TTS_VOICE", self.tts_voice.clone()),
            ("DOPE_TTS_SPEED", "1.0".into()),
            ("DOPE_AUDIO_INPUT", self.audio_input.clone()),
            ("DOPE_AUDIO_OUTPUT", self.audio_output.clone()),
            ("DOPE_VOICE_HOTKEY", self.voice_hotkey.clone()),
        ];
        for (key, value) in &settings {
            if value.len() > 2048 || value.chars().any(char::is_control) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{key} contains an invalid character or is too long"),
                ));
            }
        }
        let merged = merge_settings(original, &settings);
        AgentConfig::parse_text(paths, &merged)?;
        ensure_private_home(paths)?;
        if read_private_config(paths)? != original {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Config changed since Settings opened. Reopen Settings before saving.",
            ));
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let temporary = paths
            .root
            .join(format!(".config.env-{}-{stamp}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&temporary)?;
        let result = (|| {
            file.write_all(merged.as_bytes())?;
            file.sync_all()?;
            if read_private_config(paths)? != original {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "Config changed while saving. Reopen Settings before saving.",
                ));
            }
            fs::rename(&temporary, &paths.config)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result.map(|()| merged)
    }
}

fn setting_value<'a>(text: &'a str, wanted: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.trim().split_once('=')?;
            (key.trim() == wanted).then_some(value.trim())
        })
        .next_back()
}

fn merge_settings(original: &str, settings: &[(&str, String)]) -> String {
    let mut found = vec![false; settings.len()];
    let mut merged = String::new();
    for line in original.lines() {
        if let Some((key, _)) = line.trim().split_once('=')
            && let Some((index, (_, value))) = settings
                .iter()
                .enumerate()
                .find(|(_, (name, _))| *name == key.trim())
        {
            found[index] = true;
            merged.push_str(key.trim());
            merged.push('=');
            merged.push_str(value);
        } else {
            merged.push_str(line);
        }
        merged.push('\n');
    }
    for ((key, value), was_found) in settings.iter().zip(found) {
        if !was_found {
            merged.push_str(key);
            merged.push('=');
            merged.push_str(value);
            merged.push('\n');
        }
    }
    merged
}

fn read_private_config(paths: &AgentPaths) -> io::Result<String> {
    match fs::symlink_metadata(&paths.config) {
        Ok(metadata) => {
            if !metadata.is_file() || metadata.uid() != unsafe { libc::geteuid() } {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Config must be a regular file owned by this user",
                ));
            }
            paths.read_config()
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

fn ensure_private_home(paths: &AgentPaths) -> io::Result<()> {
    let parent = paths
        .root
        .parent()
        .ok_or_else(|| io::Error::other("Missing config parent"))?;
    let parent_meta = fs::symlink_metadata(parent)?;
    if !parent_meta.is_dir()
        || parent_meta.uid() != unsafe { libc::geteuid() }
        || parent_meta.permissions().mode() & 0o022 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "~/.config must be owned by this user and not writable by others",
        ));
    }
    if !paths.root.exists() {
        fs::DirBuilder::new().mode(0o700).create(&paths.root)?;
    }
    let metadata = fs::symlink_metadata(&paths.root)?;
    if !metadata.is_dir()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.permissions().mode() & 0o077 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Dope Agent config folder must be private (0700) and owned by this user",
        ));
    }
    Ok(())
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
        Ok(Self::for_home(Path::new(&home)))
    }

    fn for_home(home: &Path) -> Self {
        let root = home.join(".config").join("dope-agent");

        Self {
            config: root.join("config.env"),
            memory: root.join("memory.db"),
            logs: root.join("logs"),
            root,
        }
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
    use crate::context::agent_context::AgentContext;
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
    fn memory_defaults_on_and_accepts_explicit_opt_out() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = AgentPaths::new().unwrap();
        paths.config = dir.path().join("config.env");
        paths.memory = dir.path().join("memory.db");
        assert!(AgentConfig::load(&paths).unwrap().memory_enabled);
        for (value, expected) in [("false", false), ("true", true)] {
            fs::write(&paths.config, format!("DOPE_MEMORY_ENABLED={value}\n")).unwrap();
            let config = AgentConfig::load(&paths).unwrap();
            assert_eq!(config.memory_enabled, expected);
            assert!(
                config
                    .engine
                    .lock()
                    .unwrap()
                    .recent_exchanges()
                    .unwrap()
                    .is_empty()
            );
            assert!(!paths.memory_db().exists());
        }
        fs::write(&paths.config, "DOPE_MEMORY_ENABLED=yes\n").unwrap();
        assert!(AgentConfig::load(&paths).is_err());
    }

    #[test]
    fn screen_monitor_starts_off_even_when_an_old_profile_saved_on() {
        let (_dir, paths) = isolated_paths();
        let config = AgentConfig::load(&paths).unwrap();
        assert!(
            !config
                .screen_monitor_enabled
                .load(std::sync::atomic::Ordering::Acquire)
        );
        fs::create_dir(&paths.root).unwrap();
        fs::set_permissions(&paths.root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(&paths.config, "DOPE_SCREEN_MONITOR_ENABLED=true\n").unwrap();
        assert!(
            !AgentConfig::load(&paths)
                .unwrap()
                .screen_monitor_enabled
                .load(std::sync::atomic::Ordering::Acquire)
        );
        let (draft, baseline) = SettingsDraft::load(&paths).unwrap();
        let saved = draft.save(&paths, &baseline).unwrap();
        assert!(saved.contains("DOPE_SCREEN_MONITOR_ENABLED=false"));
    }

    #[test]
    fn context_timers_are_bounded_and_saved_with_settings() {
        let (_dir, paths) = isolated_paths();
        let loaded = AgentConfig::load(&paths).unwrap();
        assert_eq!(loaded.screen_capture_interval_secs, 15);
        assert_eq!(loaded.context_compaction_interval_secs, 300);
        let (mut draft, original) = SettingsDraft::load(&paths).unwrap();
        draft.screen_capture_interval_secs = "30".into();
        draft.context_compaction_interval_secs = "600".into();
        draft.save(&paths, &original).unwrap();
        let loaded = AgentConfig::load(&paths).unwrap();
        assert_eq!(loaded.screen_capture_interval_secs, 30);
        assert_eq!(loaded.context_compaction_interval_secs, 600);
        for (key, value) in [
            ("DOPE_SCREEN_CAPTURE_INTERVAL_SECS", "1"),
            ("DOPE_SCREEN_CAPTURE_INTERVAL_SECS", "3601"),
            ("DOPE_CONTEXT_COMPACTION_INTERVAL_SECS", "0"),
            ("DOPE_CONTEXT_COMPACTION_INTERVAL_SECS", "86401"),
            ("DOPE_CONTEXT_COMPACTION_INTERVAL_SECS", "abc"),
        ] {
            fs::write(&paths.config, format!("{key}={value}\n")).unwrap();
            assert!(AgentConfig::load(&paths).is_err(), "{key}={value}");
        }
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
    fn managed_stt_selection_survives_settings_save() {
        let (_dir, paths) = isolated_paths();
        fs::create_dir_all(&paths.root).unwrap();
        fs::set_permissions(&paths.root, fs::Permissions::from_mode(0o700)).unwrap();
        let original = "DOPE_VOICE_ENABLED=true\nDOPE_STT_PROVIDER=moonshine-native\nDOPE_STT_MODEL=Moonshine English Small Streaming\nDOPE_STT_DEVICE=cpu\nDOPE_TTS_PROVIDER=voice-lab\nDOPE_TTS_MODEL=english_18m_2026-10\nDOPE_TTS_DEVICE=cpu\nDOPE_TTS_ENDPOINT=http://127.0.0.1:8765/api/tts\nDOPE_TTS_VOICE=alba\n";
        fs::write(&paths.config, original).unwrap();
        assert!(AgentConfig::load(&paths).unwrap().voice.managed_stt());
        let (draft, baseline) = SettingsDraft::load(&paths).unwrap();
        draft.save(&paths, &baseline).unwrap();
        assert!(AgentConfig::load(&paths).unwrap().voice.managed_stt());
    }

    #[test]
    fn managed_pocket_selection_survives_settings_save() {
        let (_dir, paths) = isolated_paths();
        fs::create_dir_all(&paths.root).unwrap();
        fs::set_permissions(&paths.root, fs::Permissions::from_mode(0o700)).unwrap();
        let original = "DOPE_VOICE_ENABLED=true\nDOPE_STT_PROVIDER=moonshine-native\nDOPE_STT_MODEL=Moonshine English Small Streaming\nDOPE_STT_DEVICE=cpu\nDOPE_TTS_PROVIDER=pocket-native\nDOPE_TTS_MODEL=english_18m_2026-10\nDOPE_TTS_DEVICE=cpu\nDOPE_TTS_VOICE=anna\nDOPE_TTS_SPEED=1.0\n";
        fs::write(&paths.config, original).unwrap();
        assert!(AgentConfig::load(&paths).unwrap().voice.managed_tts());
        let (draft, baseline) = SettingsDraft::load(&paths).unwrap();
        draft.save(&paths, &baseline).unwrap();
        assert!(AgentConfig::load(&paths).unwrap().voice.managed_tts());
    }

    #[test]
    fn settings_source_switch_preserves_explicit_external_endpoints_and_disabled_voice() {
        let (_dir, paths) = isolated_paths();
        fs::create_dir(&paths.root).unwrap();
        fs::set_permissions(&paths.root, fs::Permissions::from_mode(0o700)).unwrap();
        let original = "DOPE_VOICE_ENABLED=false\nDOPE_STT_PROVIDER=voice-lab\nDOPE_TTS_PROVIDER=voice-lab\nDOPE_STT_ENDPOINT=http://127.0.0.1:7777/api/transcribe\nDOPE_TTS_ENDPOINT=http://127.0.0.1:7777/api/tts\nDOPE_AUDIO_INPUT=chosen.mic\nDOPE_AUDIO_OUTPUT=chosen.speaker\n";
        fs::write(&paths.config, original).unwrap();
        let (mut draft, baseline) = SettingsDraft::load(&paths).unwrap();
        assert_eq!(draft.speech_source, "External Voice Lab");
        assert!(!draft.voice_enabled);
        draft.speech_source = "Bundled Balanced".into();
        let bundled = draft.save(&paths, &baseline).unwrap();
        assert!(bundled.contains("DOPE_STT_PROVIDER=moonshine-native"));
        assert!(bundled.contains("DOPE_VOICE_ENABLED=false"));
        assert!(bundled.contains("DOPE_STT_ENDPOINT=http://127.0.0.1:7777/api/transcribe"));
        assert!(bundled.contains("DOPE_AUDIO_INPUT=chosen.mic"));
        let (mut draft, baseline) = SettingsDraft::load(&paths).unwrap();
        draft.speech_source = "External Voice Lab".into();
        let external = draft.save(&paths, &baseline).unwrap();
        assert!(external.contains("DOPE_STT_PROVIDER=voice-lab"));
        assert!(external.contains("DOPE_TTS_ENDPOINT=http://127.0.0.1:7777/api/tts"));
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
        let _engine = ContextEngine::open_for_paths(&paths).unwrap();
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
    fn enabled_startup_reads_new_store_without_copying_history() {
        let (_dir, paths) = isolated_paths();
        let mut engine = ContextEngine::open_for_paths(&paths).unwrap();
        for n in 1..=7 {
            engine
                .commit_exchange(&format!("turn {n}"), &format!("answer {n}"), n == 5)
                .unwrap();
        }
        drop(engine);
        fs::write(&paths.config, "DOPE_MEMORY_ENABLED=true\n").unwrap();
        for _ in 0..2 {
            let mut settings = AgentConfig::load(&paths).unwrap();
            settings.start_memory(&paths).unwrap();
            let records = settings.engine.lock().unwrap().recent_exchanges().unwrap();
            assert_eq!(records.len(), 7);
            let context = AgentContext::from_stored(records);
            let normal =
                serde_json::to_string(&context.build_prompt("latest", &settings.budget).unwrap())
                    .unwrap();
            let tool = serde_json::to_string(
                &context
                    .build_tool_prompt("next action", &settings.budget)
                    .unwrap(),
            )
            .unwrap();
            assert!(normal.contains("turn 1"));
            assert!(normal.contains("answer 7"));
            assert!(normal.contains("answer 5"));
            assert!(!tool.contains("answer 5"));
            assert_eq!(
                settings.start_memory(&paths).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
        }
    }

    #[test]
    fn disabled_startup_uses_memory_only_and_legacy_file_is_rejected() {
        let (_dir, mut paths) = isolated_paths();
        paths.config = paths.root.parent().unwrap().join("disabled.env");
        fs::write(&paths.config, "DOPE_MEMORY_ENABLED=false\n").unwrap();
        let mut disabled = AgentConfig::load(&paths).unwrap();
        disabled.start_memory(&paths).unwrap();
        assert!(!paths.root.exists());
        disabled
            .engine
            .lock()
            .unwrap()
            .commit_exchange("current", "answer", false)
            .unwrap();
        assert_eq!(
            disabled
                .engine
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()
                .len(),
            1
        );
        drop(disabled);
        let reloaded = AgentConfig::load(&paths).unwrap();
        assert!(
            reloaded
                .engine
                .lock()
                .unwrap()
                .recent_exchanges()
                .unwrap()
                .is_empty()
        );
        assert!(!paths.root.exists());

        fs::create_dir(&paths.root).unwrap();
        fs::set_permissions(&paths.root, fs::Permissions::from_mode(0o700)).unwrap();
        let connection = rusqlite::Connection::open(paths.memory_db()).unwrap();
        connection
            .execute_batch("CREATE TABLE exchanges (id INTEGER); PRAGMA user_version = 1")
            .unwrap();
        drop(connection);
        fs::set_permissions(paths.memory_db(), fs::Permissions::from_mode(0o600)).unwrap();
        let before = fs::read(paths.memory_db()).unwrap();
        fs::write(&paths.config, "DOPE_MEMORY_ENABLED=true\n").unwrap();
        let mut enabled = AgentConfig::load(&paths).unwrap();
        assert!(enabled.start_memory(&paths).is_err());
        assert_eq!(fs::read(paths.memory_db()).unwrap(), before);
    }
    #[test]
    fn settings_save_preserves_comments_and_creates_private_config() {
        let (_dir, paths) = isolated_paths();
        fs::create_dir(&paths.root).unwrap();
        fs::set_permissions(&paths.root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(&paths.config, "# owner note\nDOPE_AGENT_MODEL=old-model\n").unwrap();
        let (mut draft, original) = SettingsDraft::load(&paths).unwrap();
        draft.model = "new-model".into();
        draft.audio_input = "alsa_input.microphone".into();
        draft.voice_enabled = true;
        let saved = draft.save(&paths, &original).unwrap();
        assert!(saved.starts_with("# owner note\nDOPE_AGENT_MODEL=new-model\n"));
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), saved);
        assert_eq!(
            fs::metadata(&paths.config).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let loaded = AgentConfig::load(&paths).unwrap();
        assert_eq!(loaded.model, "new-model");
        assert!(loaded.voice.enabled());
        assert_eq!(loaded.voice.input_device(), "alsa_input.microphone");
    }

    #[test]
    fn settings_reject_invalid_and_concurrent_edits_without_overwriting() {
        let (_dir, paths) = isolated_paths();
        let (mut draft, original) = SettingsDraft::load(&paths).unwrap();
        draft.endpoint = "https://example.com/model".into();
        assert!(draft.save(&paths, &original).is_err());
        assert!(!paths.root.exists());

        draft.endpoint = "http://127.0.0.1:1234/v1/chat/completions".into();
        fs::create_dir(&paths.root).unwrap();
        fs::set_permissions(&paths.root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(&paths.config, "# changed in editor\n").unwrap();
        assert_eq!(
            draft.save(&paths, &original).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            fs::read_to_string(&paths.config).unwrap(),
            "# changed in editor\n"
        );
    }

    #[test]
    fn settings_reject_symlinked_config() {
        let (dir, paths) = isolated_paths();
        fs::create_dir(&paths.root).unwrap();
        fs::set_permissions(&paths.root, fs::Permissions::from_mode(0o700)).unwrap();
        let other = dir.path().join("other.env");
        fs::write(&other, "DOPE_AGENT_MODEL=private\n").unwrap();
        std::os::unix::fs::symlink(&other, &paths.config).unwrap();
        assert_eq!(
            SettingsDraft::load(&paths).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            fs::read_to_string(&other).unwrap(),
            "DOPE_AGENT_MODEL=private\n"
        );
    }
}
