use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::ffi::{CStr, OsStr};
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

use super::{AssistantWindow, hotkey};
use crate::config::{AgentConfig, AgentPaths, SettingsDraft};
use crate::protocol::{
    ObservationAction, ObservationPhase, ObservationScope, ObservationStatus, Request, Response,
    SpeechRuntimeStatus,
};
use crate::voice::VoiceConfig;
use crate::voice_capture::ReleaseLatch;

fn refresh_observed_status(window: slint::Weak<AssistantWindow>, endpoint: String) {
    let _ = std::thread::Builder::new()
        .name("desktop-settings-status".into())
        .spawn(move || {
            let speech = crate::ipc::request_with_approval(&Request::SpeechStatus, &mut |_, _| Ok(false));
            let reasoning = reqwest::Url::parse(&endpoint)
                .ok()
                .and_then(|url| {
                    let addresses = (url.host_str()?.to_owned(), url.port_or_known_default()?)
                        .to_socket_addrs()
                        .ok()?;
                    Some(addresses.into_iter().any(|address| {
                        TcpStream::connect_timeout(&address, Duration::from_millis(500)).is_ok()
                    }))
                })
                .unwrap_or(false);
            let _ = window.upgrade_in_event_loop(move |ui| {
                if !ui.get_settings_open() { return; }
                let state = |status: SpeechRuntimeStatus| format!("{:?}{}", status.state,
                    status.reason.map_or(String::new(), |reason| format!(": {reason}")));
                ui.set_settings_speech_status(match speech {
                    Ok(Response::SpeechStatus { stt, tts, description, .. }) =>
                        format!("{description}\nSTT: {}; TTS: {}", state(stt), state(tts)),
                    Ok(Response::Error { message }) => format!("Speech status unavailable: {message}"),
                    _ => "Speech status unavailable: agent not responding".to_owned(),
                }.into());
                ui.set_settings_reasoning_status(if reasoning {
                    "Reasoning server reachable; model readiness is unverified."
                } else {
                    "Reasoning server unavailable; text and speech answers need a separately loaded model."
                }.into());
            });
        });
}

fn refresh_observed_status(window: slint::Weak<AssistantWindow>, endpoint: String) {
    let _ = std::thread::Builder::new()
        .name("desktop-settings-status".into())
        .spawn(move || {
            let speech = crate::ipc::request_with_approval(&Request::SpeechStatus, &mut |_, _| Ok(false));
            let reasoning = reqwest::Url::parse(&endpoint)
                .ok()
                .and_then(|url| {
                    let addresses = (url.host_str()?.to_owned(), url.port_or_known_default()?)
                        .to_socket_addrs()
                        .ok()?;
                    Some(addresses.into_iter().any(|address| {
                        TcpStream::connect_timeout(&address, Duration::from_millis(500)).is_ok()
                    }))
                })
                .unwrap_or(false);
            let _ = window.upgrade_in_event_loop(move |ui| {
                if !ui.get_settings_open() { return; }
                let state = |status: SpeechRuntimeStatus| format!("{:?}{}", status.state,
                    status.reason.map_or(String::new(), |reason| format!(": {reason}")));
                ui.set_settings_speech_status(match speech {
                    Ok(Response::SpeechStatus { stt, tts, description, .. }) =>
                        format!("{description}\nSTT: {}; TTS: {}", state(stt), state(tts)),
                    Ok(Response::Error { message }) => format!("Speech status unavailable: {message}"),
                    _ => "Speech status unavailable: agent not responding".to_owned(),
                }.into());
                ui.set_settings_reasoning_status(if reasoning {
                    "Reasoning server reachable; model readiness is unverified."
                } else {
                    "Reasoning server unavailable; text and speech answers need a separately loaded model."
                }.into());
            });
        });
}

fn show_observation_status(ui: &AssistantWindow, status: &ObservationStatus) {
    if ui.get_observation_epoch() != status.epoch.to_string() {
        ui.set_storage_confirming(false);
    }
    let phase = observation_phase_label(status.phase);
    ui.set_observation_phase(phase.into());
    ui.set_observation_active_window_id(match &status.scope {
        Some(ObservationScope::Window { id })
            if status.phase == ObservationPhase::Armed && status.capture_supported =>
        {
            id.to_string().into()
        }
        _ => "".into(),
    });
    ui.set_observation_epoch(status.epoch.to_string().into());
    ui.set_storage_phase(storage_phase_label(status.storage_phase).into());
    let current = crate::commands::observation_status_text(status);
    let error = ui.get_observation_error();
    ui.set_observation_status(if error.is_empty() {
        current.into()
    } else {
        format!("{error}\n{current}").into()
    });
}

fn storage_phase_label(phase: crate::protocol::StoragePhase) -> &'static str {
    match phase {
        crate::protocol::StoragePhase::Off => "off",
        crate::protocol::StoragePhase::Armed => "armed",
        crate::protocol::StoragePhase::Paused => "paused",
        crate::protocol::StoragePhase::Expired => "expired",
    }
}

pub(super) fn observation_phase_label(phase: ObservationPhase) -> &'static str {
    match phase {
        ObservationPhase::Off => "off",
        ObservationPhase::Armed => "armed",
        ObservationPhase::Capturing => "capturing",
        ObservationPhase::SendingImage => "sending image",
        ObservationPhase::Paused => "paused",
        ObservationPhase::Expired => "expired",
    }
}

/// Poll permission, not screen content, so a replaced client reads daemon truth.
fn fetch_observation_status(window: slint::Weak<AssistantWindow>, generation: Arc<AtomicU64>) {
    let id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let _ = std::thread::Builder::new()
        .name("desktop-observation-status".into())
        .spawn(move || {
            let result =
                crate::ipc::request_with_approval(&Request::ObservationStatus, &mut |_, _| {
                    Ok(false)
                });
            let _ = window.upgrade_in_event_loop(move |ui| {
                if generation.load(Ordering::Relaxed) != id || ui.get_observation_busy() {
                    return;
                }
                match result {
                    Ok(Response::ObservationStatus { status }) => {
                        show_observation_status(&ui, &status)
                    }
                    Ok(Response::Error { message }) => {
                        ui.set_observation_phase("unavailable".into());
                        ui.set_storage_phase("unavailable".into());
                        ui.set_observation_epoch("".into());
                        ui.set_observation_active_window_id("".into());
                        ui.set_observation_status(
                            format!("Screen status unavailable: {message}").into(),
                        );
                    }
                    _ => {
                        ui.set_observation_phase("unavailable".into());
                        ui.set_storage_phase("unavailable".into());
                        ui.set_observation_epoch("".into());
                        ui.set_observation_active_window_id("".into());
                        ui.set_observation_status(
                            "Screen status unavailable: agent not responding".into(),
                        );
                    }
                }
            });
        });
}

fn schedule_observation_poll(window: slint::Weak<AssistantWindow>, generation: Arc<AtomicU64>) {
    slint::Timer::single_shot(Duration::from_secs(2), move || {
        if let Some(ui) = window.upgrade() {
            if !ui.get_observation_busy() {
                fetch_observation_status(window.clone(), generation.clone());
            }
            schedule_observation_poll(window, generation);
        }
    });
}

fn parse_window_id(raw: &str) -> io::Result<u32> {
    raw.strip_prefix("0x")
        .map_or_else(|| raw.parse::<u32>(), |hex| u32::from_str_radix(hex, 16))
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Enter a valid X11 window ID"))
}

#[derive(Clone)]
struct DeviceChoices(Vec<(String, String)>); // (display label, exact PulseAudio name)

impl DeviceChoices {
    fn model(&self) -> ModelRc<SharedString> {
        ModelRc::new(VecModel::from(
            self.0
                .iter()
                .map(|(label, _)| label.clone().into())
                .collect::<Vec<_>>(),
        ))
    }

    fn label(&self, name: &str) -> String {
        self.0
            .iter()
            .find(|(_, id)| id == name)
            .map_or_else(|| name.to_owned(), |(label, _)| label.clone())
    }

    fn name(&self, label: &str) -> io::Result<String> {
        self.0
            .iter()
            .find(|(shown, _)| shown == label)
            .map(|(_, id)| id.clone())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Choose an audio device from the list",
                )
            })
    }
}

fn devices(kind: &str, selected: &str) -> io::Result<DeviceChoices> {
    let output = Command::new("/usr/bin/pactl")
        .args(["list", kind])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "Audio device list unavailable: {}",
            output.status
        )));
    }
    let listing = std::str::from_utf8(&output.stdout)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid audio device listing"))?;
    Ok(device_options(listing, selected, kind == "sources"))
}

fn device_options(listing: &str, selected: &str, microphones_only: bool) -> DeviceChoices {
    let mut options = vec![("System default".to_owned(), "default".to_owned())];
    let mut name = None::<&str>;
    for line in listing.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("Name: ") {
            name = Some(value);
        } else if let Some(description) = line.strip_prefix("Description: ")
            && let Some(id) = name.take()
            && !id.is_empty()
            && (!microphones_only || !id.ends_with(".monitor"))
            && !options.iter().any(|(_, existing)| existing == id)
        {
            // PulseAudio descriptions can share a long hardware prefix; show the distinctive end.
            let mut label = if description.chars().count() > 35 {
                let tail = description.chars().rev().take(34).collect::<String>();
                format!("…{}", tail.chars().rev().collect::<String>())
            } else {
                description.to_owned()
            };
            if options.iter().any(|(existing, _)| existing == &label) {
                label = format!("{description} ({})", options.len());
            }
            options.push((label, id.to_owned()));
        }
    }
    if !options.iter().any(|(_, id)| id == selected) {
        options.push((format!("Unavailable: {selected}"), selected.to_owned()));
    }
    DeviceChoices(options)
}

fn system_default(kind: &str) -> io::Result<String> {
    let output = Command::new("/usr/bin/pactl")
        .arg(format!("get-default-{kind}"))
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("System default audio device unavailable"));
    }
    Ok(std::str::from_utf8(&output.stdout)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid audio device name"))?
        .trim()
        .to_owned())
}

fn is_installed_profile(
    executable: &Path,
    home: &Path,
    account_home: &Path,
    runtime: &Path,
    uid: u32,
) -> bool {
    home == account_home
        && std::fs::canonicalize(account_home.join(".local/bin/dope-agent"))
            .is_ok_and(|installed| installed == executable)
        && runtime == Path::new(&format!("/run/user/{uid}"))
}

fn account_home(uid: libc::uid_t) -> io::Result<PathBuf> {
    let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut buffer = vec![0_i8; 4096];
    let mut result = std::ptr::null_mut();
    // SAFETY: getpwuid_r writes into the supplied entry and buffer; the C string is read before
    // the buffer is dropped. The result pointer is checked before dereferencing it.
    let code = unsafe {
        libc::getpwuid_r(
            uid,
            entry.as_mut_ptr(),
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut result,
        )
    };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code));
    }
    if result.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "User home unavailable",
        ));
    }
    // SAFETY: getpwuid_r succeeded, and pw_dir points into the live buffer above.
    let directory = unsafe { CStr::from_ptr((*result).pw_dir) };
    Ok(PathBuf::from(OsStr::from_bytes(directory.to_bytes())))
}

fn may_restart_user_service() -> bool {
    let (Ok(executable), Some(home), Some(runtime)) = (
        std::env::current_exe(),
        std::env::var_os("HOME"),
        std::env::var_os("XDG_RUNTIME_DIR"),
    ) else {
        return false;
    };
    // SAFETY: geteuid only reads the calling process's effective user ID.
    let uid = unsafe { libc::geteuid() };
    let Ok(account_home) = account_home(uid) else {
        return false;
    };
    is_installed_profile(
        &executable,
        Path::new(&home),
        &account_home,
        Path::new(&runtime),
        uid,
    )
}

fn restart_user_service() -> io::Result<()> {
    let output = Command::new("/usr/bin/systemctl")
        .args(["--user", "restart", "dope-agent"])
        .output()?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "user service restart failed ({}): {}",
            output.status,
            detail.trim().chars().take(300).collect::<String>()
        )));
    }
    let active = Command::new("/usr/bin/systemctl")
        .args(["--user", "is-active", "--quiet", "dope-agent"])
        .status()?;
    if !active.success() {
        return Err(io::Error::other(
            "agent service is not active after restart",
        ));
    }
    Ok(())
}

pub(super) fn install(
    window: &AssistantWindow,
    voice_config: Rc<RefCell<Option<VoiceConfig>>>,
    hotkey_guard: Rc<RefCell<Option<hotkey::HotkeyGuard>>>,
    hotkey_origin: Arc<AtomicBool>,
    hotkey_release: Arc<Mutex<Option<ReleaseLatch>>>,
) {
    let observation_generation = Arc::new(AtomicU64::new(0));
    fetch_observation_status(window.as_weak(), observation_generation.clone());
    schedule_observation_poll(window.as_weak(), observation_generation.clone());
    let applied_generation = observation_generation.clone();
    let observation_window = window.as_weak();
    window.on_observation_action(move |name| {
        let Some(ui) = observation_window.upgrade() else { return; };
        if ui.get_observation_busy() { return; }
        let Ok(expected_epoch) = ui.get_observation_epoch().parse::<u64>() else {
            let message = "Screen status is stale or unavailable. Refresh before changing permission.";
            ui.set_observation_error(message.into());
            ui.set_observation_status(message.into());
            return;
        };
        let action = match name.as_str() {
            "grant" => {
                let (Ok(id), Ok(seconds)) = (
                    parse_window_id(&ui.get_observation_window_id()),
                    ui.get_observation_seconds().parse::<u32>(),
                ) else {
                    let message = "Enter a valid window ID and duration in seconds.";
                    ui.set_observation_error(message.into());
                    ui.set_observation_status(message.into());
                    return;
                };
                ObservationAction::Grant {
                    scope: ObservationScope::Window { id },
                    excluded_apps: ui.get_observation_excluded_apps().split(',')
                        .map(str::trim).filter(|app| !app.is_empty()).map(str::to_owned).collect(),
                    seconds,
                }
            }
            "pause" => ObservationAction::Pause,
            "resume" => ObservationAction::Resume,
            "revoke" => ObservationAction::Revoke,
            "storage-grant" => {
                let (Ok(id), Ok(seconds)) = (
                    ui.get_storage_confirm_window_id().parse::<u32>(),
                    ui.get_storage_confirm_seconds().parse::<u32>(),
                ) else {
                    ui.set_observation_error("Active selected window and duration required.".into());
                    return;
                };
                if ui.get_observation_active_window_id() != id.to_string() {
                    ui.set_observation_error("Selected window changed; confirm storage again.".into());
                    return;
                }
                ObservationAction::StoreGrant { scope: ObservationScope::Window { id }, seconds }
            }
            "storage-pause" => ObservationAction::StorePause,
            "storage-resume" => ObservationAction::StoreResume,
            "storage-revoke" => ObservationAction::StoreRevoke,
            _ => return,
        };
        let expected_summary = match &action {
            ObservationAction::Grant { scope, excluded_apps, seconds } => Some(format!(
                "Allow on-demand screen observation of {scope:?} for {seconds} seconds; excluded apps: {}",
                if excluded_apps.is_empty() { "none".to_owned() } else { excluded_apps.join(", ") }
            )),
            ObservationAction::StoreGrant { scope, seconds } => Some(format!(
                "Separately allow future minimized screen interpretations from {scope:?} to be saved for up to {seconds} seconds while capture and general memory remain enabled. Existing records require Forget to remove."
            )),
            _ => None,
        };
        ui.set_observation_busy(true);
        ui.set_observation_error("".into());
        ui.set_observation_status("Updating screen permission...".into());
        let id = observation_generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let result_window = observation_window.clone();
        let result_generation = observation_generation.clone();
        let spawn = std::thread::Builder::new().name("desktop-observation-change".into()).spawn(move || {
            let result = crate::ipc::request_with_approval(
                &Request::ObservationChange { expected_epoch, action },
                &mut |_, summary| Ok(expected_summary.as_deref() == Some(summary)),
            );
            let _ = result_window.upgrade_in_event_loop(move |ui| {
                if result_generation.load(Ordering::Relaxed) != id { return; }
                ui.set_observation_busy(false);
                match result {
                    Ok(Response::ObservationStatus { status }) => show_observation_status(&ui, &status),
                    Ok(Response::Error { message }) => {
                        ui.set_observation_error(format!("Screen permission unchanged: {message}.").into());
                        fetch_observation_status(ui.as_weak(), result_generation.clone());
                    }
                    other => {
                        ui.set_observation_error(format!("Screen permission unavailable: {other:?}").into());
                        fetch_observation_status(ui.as_weak(), result_generation.clone());
                    }
                }
            });
        });
        if let Err(error) = spawn {
            ui.set_observation_busy(false);
            ui.set_observation_status(format!("Could not start screen permission request: {error}").into());
        }
    });

    let applied_window = window.as_weak();
    window.on_settings_restart_finished(move |restarted, error| {
        let Some(ui) = applied_window.upgrade() else {
            return;
        };
        ui.set_settings_busy(false);
        if !restarted {
            ui.set_settings_status(format!("Saved, but not applied: {error}").into());
            return;
        }
        let loaded = AgentPaths::new()
            .map_err(io::Error::other)
            .and_then(|paths| AgentConfig::load(&paths));
        let config = match loaded {
            Ok(config) => config.voice,
            Err(error) => {
                hotkey_guard.borrow_mut().take();
                *voice_config.borrow_mut() = None;
                ui.set_voice_available(false);
                ui.set_settings_status(
                    format!("Agent restarted, but desktop reload failed: {error}").into(),
                );
                return;
            }
        };
        let enabled = config.enabled();
        *voice_config.borrow_mut() = enabled.then_some(config.clone());
        ui.set_voice_available(enabled);
        ui.set_voice_status("".into());
        hotkey_guard.borrow_mut().take();
        if let Some(binding) = enabled.then(|| config.hotkey()).flatten() {
            match hotkey::start(
                binding,
                ui.as_weak(),
                hotkey_origin.clone(),
                hotkey_release.clone(),
            ) {
                Ok(guard) => *hotkey_guard.borrow_mut() = Some(guard),
                Err(error) => {
                    ui.set_voice_status(format!("Voice hotkey unavailable: {error}").into());
                }
            }
        }
        ui.set_settings_status("Saved and applied. Agent restarted.".into());
        fetch_observation_status(ui.as_weak(), applied_generation.clone());
        super::refresh_models(ui.as_weak());
        refresh_observed_status(
            ui.as_weak(),
            AgentPaths::new()
                .ok()
                .and_then(|paths| AgentConfig::load(&paths).ok())
                .map_or(String::new(), |config| config.endpoint),
        );
    });

    let baseline = Rc::new(RefCell::new(None::<String>));
    let input_choices = Rc::new(RefCell::new(device_options("", "default", true)));
    let output_choices = Rc::new(RefCell::new(device_options("", "default", false)));
    let open_window = window.as_weak();
    let open_baseline = baseline.clone();
    let open_inputs = input_choices.clone();
    let open_outputs = output_choices.clone();
    window.on_open_settings(move || {
        let Some(ui) = open_window.upgrade() else {
            return;
        };
        if ui.get_settings_busy() {
            return;
        }
        ui.set_observation_confirming(false);
        ui.set_storage_confirming(false);
        ui.set_settings_status("Loading settings...".into());
        let result = AgentPaths::new()
            .map_err(io::Error::other)
            .and_then(|paths| SettingsDraft::load(&paths));
        let (draft, original) = match result {
            Ok(loaded) => loaded,
            Err(error) => {
                *open_baseline.borrow_mut() = None;
                ui.set_settings_status(format!("Could not read settings: {error}").into());
                return;
            }
        };
        *open_baseline.borrow_mut() = Some(original);
        ui.set_settings_model(draft.model.into());
        ui.set_settings_endpoint(draft.endpoint.into());
        ui.set_settings_reasoning(draft.reasoning.into());
        ui.set_settings_context_tokens(draft.context_tokens.into());
        ui.set_settings_output_tokens(draft.output_tokens.into());
        ui.set_settings_headroom_tokens(draft.headroom_tokens.into());
        ui.set_settings_memory_enabled(draft.memory_enabled);
        ui.set_settings_voice_enabled(draft.voice_enabled);
        ui.set_settings_speech_source(draft.speech_source.into());
        ui.set_settings_stt_endpoint(draft.stt_endpoint.into());
        ui.set_settings_tts_endpoint(draft.tts_endpoint.into());
        ui.set_settings_tts_voice(draft.tts_voice.into());
        ui.set_settings_voice_hotkey(draft.voice_hotkey.into());
        let inputs = devices("sources", &draft.audio_input);
        let outputs = devices("sinks", &draft.audio_output);
        let audio_unavailable = inputs.is_err() || outputs.is_err();
        *open_inputs.borrow_mut() =
            inputs.unwrap_or_else(|_| device_options("", &draft.audio_input, true));
        *open_outputs.borrow_mut() =
            outputs.unwrap_or_else(|_| device_options("", &draft.audio_output, false));
        ui.set_settings_input_options(open_inputs.borrow().model());
        ui.set_settings_output_options(open_outputs.borrow().model());
        ui.set_settings_audio_input(open_inputs.borrow().label(&draft.audio_input).into());
        ui.set_settings_audio_output(open_outputs.borrow().label(&draft.audio_output).into());
        let default_input = system_default("source");
        let default_output = system_default("sink");
        ui.set_settings_device_help(
            match (&default_input, &default_output) {
                (Ok(input), Ok(output)) => format!(
                    "System defaults: mic {}; speakers {}",
                    open_inputs.borrow().label(input),
                    open_outputs.borrow().label(output)
                ),
                _ => "System audio defaults unavailable.".to_owned(),
            }
            .into(),
        );
        let status = if draft.audio_input.ends_with(".monitor")
            || (draft.audio_input == "default"
                && default_input
                    .as_ref()
                    .is_ok_and(|name| name.ends_with(".monitor")))
        {
            "Selected input is a speaker monitor, not a microphone. Choose a microphone."
        } else {
            "Choose a device, then Save to apply."
        };
        ui.set_settings_status(
            if audio_unavailable {
                "Audio devices could not be listed; check your sound service."
            } else {
                status
            }
            .into(),
        );
        refresh_observed_status(ui.as_weak(), ui.get_settings_endpoint().to_string());
    });

    let save_window = window.as_weak();
    let save_inputs = input_choices.clone();
    let save_outputs = output_choices.clone();
    window.on_save_settings(move || {
        let Some(ui) = save_window.upgrade() else {
            return;
        };
        if ui.get_settings_busy() {
            return;
        }
        if matches!(
            ui.get_inference_state().as_str(),
            "processing" | "approval" | "settling"
        ) || !matches!(ui.get_voice_state().as_str(), "idle" | "error" | "preview")
        {
            ui.set_settings_status("Wait for the current request to finish before saving.".into());
            return;
        }
        let Some(original) = baseline.borrow().clone() else {
            ui.set_settings_status("Open Settings again before saving.".into());
            return;
        };
        let draft = SettingsDraft {
            model: ui.get_settings_model().to_string(),
            endpoint: ui.get_settings_endpoint().to_string(),
            reasoning: ui.get_settings_reasoning().to_string(),
            context_tokens: ui.get_settings_context_tokens().to_string(),
            output_tokens: ui.get_settings_output_tokens().to_string(),
            headroom_tokens: ui.get_settings_headroom_tokens().to_string(),
            memory_enabled: ui.get_settings_memory_enabled(),
            voice_enabled: ui.get_settings_voice_enabled(),
            speech_source: ui.get_settings_speech_source().to_string(),
            audio_input: ui.get_settings_audio_input().to_string(),
            audio_output: ui.get_settings_audio_output().to_string(),
            stt_endpoint: ui.get_settings_stt_endpoint().to_string(),
            tts_endpoint: ui.get_settings_tts_endpoint().to_string(),
            tts_voice: ui.get_settings_tts_voice().to_string(),
            voice_hotkey: ui.get_settings_voice_hotkey().to_string(),
        };
        let result = (|| {
            let mut draft = draft;
            draft.audio_input = save_inputs.borrow().name(&draft.audio_input)?;
            draft.audio_output = save_outputs.borrow().name(&draft.audio_output)?;
            if draft.voice_enabled {
                crate::voice_capture::validate_device(&draft.audio_input, "sources")?;
                crate::voice_capture::validate_device(&draft.audio_output, "sinks")?;
            }
            let paths = AgentPaths::new().map_err(io::Error::other)?;
            draft.save(&paths, &original)
        })();
        match result {
            Ok(saved) => {
                *baseline.borrow_mut() = Some(saved);
                if !may_restart_user_service() {
                    ui.set_settings_status(
                        "Saved in this profile. Restart its agent and desktop to apply.".into(),
                    );
                    return;
                }
                ui.set_settings_busy(true);
                ui.set_settings_status("Saved. Restarting agent...".into());
                let result_window = save_window.clone();
                let spawn = std::thread::Builder::new()
                    .name("desktop-settings-restart".into())
                    .spawn(move || {
                        let result = restart_user_service();
                        let _ = result_window.upgrade_in_event_loop(move |ui| {
                            ui.invoke_settings_restart_finished(
                                result.is_ok(),
                                result
                                    .err()
                                    .map_or_else(String::new, |error| error.to_string())
                                    .into(),
                            );
                        });
                    });
                if let Err(error) = spawn {
                    ui.invoke_settings_restart_finished(
                        false,
                        format!("could not start restart: {error}").into(),
                    );
                }
            }
            Err(error) => ui.set_settings_status(format!("Not saved: {error}").into()),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_status_has_distinct_visible_phases() {
        assert_eq!(observation_phase_label(ObservationPhase::Off), "off");
        assert_eq!(observation_phase_label(ObservationPhase::Armed), "armed");
        assert_eq!(
            observation_phase_label(ObservationPhase::Capturing),
            "capturing"
        );
        assert_eq!(
            observation_phase_label(ObservationPhase::SendingImage),
            "sending image"
        );
        assert_eq!(observation_phase_label(ObservationPhase::Paused), "paused");
        assert_eq!(
            observation_phase_label(ObservationPhase::Expired),
            "expired"
        );
    }

    #[test]
    fn only_installed_binary_with_account_home_and_runtime_may_restart() {
        let directory = tempfile::tempdir().unwrap();
        let home = directory.path();
        let version = home.join(".local/share/dope-agent/versions/test/bin/dope-agent");
        std::fs::create_dir_all(version.parent().unwrap()).unwrap();
        std::fs::create_dir_all(home.join(".local/bin")).unwrap();
        std::fs::write(&version, b"test").unwrap();
        std::os::unix::fs::symlink(&version, home.join(".local/bin/dope-agent")).unwrap();
        let runtime = Path::new("/run/user/1000");
        assert!(is_installed_profile(&version, home, home, runtime, 1000));
        assert!(!is_installed_profile(
            &version,
            Path::new("/tmp/test-home"),
            home,
            runtime,
            1000,
        ));
        assert!(!is_installed_profile(
            &version,
            home,
            home,
            Path::new("/tmp/test-runtime"),
            1000,
        ));
        assert!(!is_installed_profile(
            &home.join("dev/dope-agent/target/debug/dope-agent"),
            home,
            home,
            runtime,
            1000,
        ));
    }

    #[test]
    fn lists_default_and_exact_audio_names() {
        let options = device_options(
            "Source #1\n\tName: alsa_input.mic\n\tDescription: Built-in microphone\nSource #2\n\tName: output.monitor\n\tDescription: Speaker monitor\n",
            "missing.mic",
            true,
        );
        assert_eq!(
            options.name("Built-in microphone").unwrap(),
            "alsa_input.mic"
        );
        assert_eq!(options.label("missing.mic"), "Unavailable: missing.mic");
        assert_eq!(options.0.len(), 3);
    }

    #[test]
    fn long_descriptions_show_distinctive_suffixes() {
        let options = device_options(
            "Source #1\n\tName: internal.mic\n\tDescription: ACP/ACP3X/ACP6x Audio Coprocessor SoundWire Microphones\nSource #2\n\tName: headset.mic\n\tDescription: ACP/ACP3X/ACP6x Audio Coprocessor Headset Mono Microphone\n",
            "default",
            true,
        );
        assert!(
            options
                .label("internal.mic")
                .contains("SoundWire Microphones")
        );
        assert!(
            options
                .label("headset.mic")
                .contains("Headset Mono Microphone")
        );
        assert_eq!(
            options.name(&options.label("headset.mic")).unwrap(),
            "headset.mic"
        );
    }
}
