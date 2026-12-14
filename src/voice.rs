//! Bounded client for the existing local Voice Lab HTTP contract.

use std::io::{self, Read};
use std::time::Duration;
use std::{fs::File, path::Path};

use reqwest::{Url, blocking::Client};
use serde::Deserialize;

const STT_MODEL: &str = "Moonshine English Small Streaming";
const TTS_MODEL: &str = "english_18m_2026-10";
pub(crate) const MAX_WAV_BYTES: usize = 960_044; // 30 s of mono 16 kHz signed 16-bit PCM plus header.
pub(crate) const MAX_TTS_BYTES: usize = 6_000_000;

#[derive(Default)]
pub(crate) struct VoiceSettings {
    pub(crate) enabled: bool,
    pub(crate) mode: String,
    pub(crate) stt_provider: Option<String>,
    pub(crate) stt_model: Option<String>,
    pub(crate) stt_device: Option<String>,
    pub(crate) stt_endpoint: Option<String>,
    pub(crate) tts_provider: Option<String>,
    pub(crate) tts_model: Option<String>,
    pub(crate) tts_device: Option<String>,
    pub(crate) tts_endpoint: Option<String>,
    pub(crate) tts_voice: Option<String>,
    pub(crate) tts_speed: Option<f32>,
    pub(crate) audio_input: String,
    pub(crate) audio_output: String,
    pub(crate) hotkey: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HotkeyBinding {
    pub(crate) keycode: u8,
    pub(crate) modifiers: u16,
}

fn parse_hotkey(value: &str) -> io::Result<Option<HotkeyBinding>> {
    if value.eq_ignore_ascii_case("off") {
        return Ok(None);
    }
    let mut modifiers = 0_u16;
    let mut keycode = None;
    for part in value.split('+') {
        let part = part.trim().to_ascii_lowercase();
        let mask = match part.as_str() {
            "shift" => 1_u16,
            "control" | "ctrl" => 4,
            "alt" => 8,
            "super" => 64,
            _ => 0,
        };
        if mask != 0 {
            if modifiers & mask != 0 {
                return Err(invalid("Duplicate voice hotkey modifier"));
            }
            modifiers |= mask;
            continue;
        }
        let Some(raw) = part.strip_prefix("keycode:") else {
            return Err(invalid(
                "Voice hotkey needs an X11 keycode:8-255 and optional Shift/Control/Alt/Super",
            ));
        };
        let code = raw
            .parse::<u8>()
            .map_err(|_| invalid("Invalid X11 hotkey keycode"))?;
        if code < 8 || keycode.replace(code).is_some() {
            return Err(invalid("Voice hotkey needs one X11 keycode from 8 to 255"));
        }
    }
    Ok(Some(HotkeyBinding {
        keycode: keycode.ok_or_else(|| invalid("Voice hotkey has no keycode"))?,
        modifiers,
    }))
}

#[derive(Clone, Default)]
pub(crate) struct VoiceConfig {
    enabled: bool,
    stt: Option<Url>,
    managed_stt: bool,
    managed_tts: bool,
    tts: Option<Url>,
    voice: Option<String>,
    input: String,
    output: String,
    hotkey: Option<HotkeyBinding>,
}

impl TryFrom<VoiceSettings> for VoiceConfig {
    type Error = io::Error;

    fn try_from(settings: VoiceSettings) -> io::Result<Self> {
        if !settings.mode.is_empty() && settings.mode != "push-to-talk" {
            return Err(invalid("Only push-to-talk voice mode is supported"));
        }
        for (name, value, expected) in [
            ("DOPE_STT_MODEL", &settings.stt_model, STT_MODEL),
            ("DOPE_STT_DEVICE", &settings.stt_device, "cpu"),
            ("DOPE_TTS_MODEL", &settings.tts_model, TTS_MODEL),
            ("DOPE_TTS_DEVICE", &settings.tts_device, "cpu"),
        ] {
            if value.as_deref().is_some_and(|value| value != expected) {
                return Err(invalid(format!(
                    "{name} currently supports only {expected}"
                )));
            }
        }
        let managed_stt = settings.stt_provider.as_deref() == Some("moonshine-native");
        let managed_tts = settings.tts_provider.as_deref() == Some("pocket-native");
        if settings
            .stt_provider
            .as_deref()
            .is_some_and(|v| v != "voice-lab" && v != "moonshine-native")
        {
            return Err(invalid(
                "DOPE_STT_PROVIDER must be voice-lab or moonshine-native",
            ));
        }
        if settings
            .tts_provider
            .as_deref()
            .is_some_and(|v| v != "voice-lab" && v != "pocket-native")
        {
            return Err(invalid(
                "DOPE_TTS_PROVIDER must be voice-lab or pocket-native",
            ));
        }
        if settings.tts_speed.is_some_and(|speed| speed != 1.0) {
            return Err(invalid("Pocket TTS supports only speed 1.0"));
        }
        if settings
            .tts_voice
            .as_deref()
            .is_some_and(|v| v != "alba" && v != "anna")
        {
            return Err(invalid("Pocket TTS voice must be alba or anna"));
        }
        let stt = settings
            .stt_endpoint
            .as_deref()
            .map(|v| exact_url(v, "/api/transcribe"))
            .transpose()?;
        let tts = settings
            .tts_endpoint
            .as_deref()
            .map(|v| exact_url(v, "/api/tts"))
            .transpose()?;
        if settings.enabled
            && ((!managed_stt && stt.is_none())
                || (!managed_tts && tts.is_none())
                || settings.tts_voice.is_none()
                || settings.stt_provider.is_none()
                || settings.stt_model.is_none()
                || settings.stt_device.is_none()
                || settings.tts_provider.is_none()
                || settings.tts_model.is_none()
                || settings.tts_device.is_none())
        {
            return Err(invalid(
                "Enabled voice requires explicit STT/TTS provider, model, device and voice (plus endpoint for each Voice Lab provider)",
            ));
        }
        let input = if settings.audio_input.is_empty() {
            "default"
        } else {
            &settings.audio_input
        };
        let output = if settings.audio_output.is_empty() {
            "default"
        } else {
            &settings.audio_output
        };
        if input.len() > 128
            || output.len() > 128
            || input.chars().any(char::is_control)
            || output.chars().any(char::is_control)
        {
            return Err(invalid("Audio device identifier exceeds 128 bytes"));
        }
        Ok(Self {
            enabled: settings.enabled,
            stt,
            managed_stt,
            managed_tts,
            tts,
            voice: settings.tts_voice,
            input: input.to_owned(),
            output: output.to_owned(),
            hotkey: settings
                .hotkey
                .as_deref()
                .map(parse_hotkey)
                .transpose()?
                .flatten(),
        })
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn exact_url(value: &str, route: &str) -> io::Result<Url> {
    let url = Url::parse(value).map_err(|_| invalid("Invalid voice endpoint URL"))?;
    if url.scheme() != "http"
        || !matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
        || url.port().is_none()
        || url.path() != route
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid(format!(
            "Voice endpoint must be an exact loopback {route} URL with explicit port"
        )));
    }
    Ok(url)
}

impl VoiceConfig {
    pub(crate) fn managed_stt(&self) -> bool {
        self.managed_stt
    }
    pub(crate) fn managed_tts(&self) -> bool {
        self.managed_tts
    }
    pub(crate) fn tts_voice(&self) -> &str {
        self.voice.as_deref().unwrap_or("alba")
    }
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }
    pub(crate) fn input_device(&self) -> &str {
        &self.input
    }
    pub(crate) fn output_device(&self) -> &str {
        &self.output
    }
    pub(crate) fn hotkey(&self) -> Option<HotkeyBinding> {
        self.hotkey
    }
    pub(crate) fn capability_report(&self) -> String {
        if !self.enabled {
            return "Voice disabled; text Ask remains available".to_owned();
        }
        format!(
            "Voice configured: STT {STT_MODEL} via {}; TTS Pocket {TTS_MODEL} via {}, voice {}; input {}; output {}. {}",
            self.stt.as_ref().map_or("managed Moonshine", Url::as_str),
            if self.managed_tts {
                "managed Pocket"
            } else {
                self.tts.as_ref().map_or("unconfigured", Url::as_str)
            },
            self.voice.as_deref().unwrap(),
            self.input,
            self.output,
            if self.managed_stt || self.managed_tts {
                "Managed runtime state follows; audio devices are unverified by this command."
            } else {
                "Loaded identities and devices are unverified by this command."
            }
        )
    }

    pub(crate) fn transcribe(&self, wav: &[u8]) -> io::Result<String> {
        if !self.enabled {
            return Err(invalid("Voice is disabled"));
        }
        let (encoding, channels, rate, bits, data_bytes) = validate_wav(wav, MAX_WAV_BYTES)?;
        if (encoding, channels, rate, bits) != (1, 1, 16_000, 16) || data_bytes > 30 * 16_000 * 2 {
            return Err(invalid(
                "Transcription requires at most 30 seconds of mono 16 kHz PCM16 WAV",
            ));
        }
        if self.managed_stt {
            return Err(invalid(
                "Managed transcription must use the daemon's native adapter",
            ));
        }
        let response = client()?
            .post(self.stt.as_ref().unwrap().clone())
            .header("Content-Type", "audio/wav")
            .body(wav.to_vec())
            .send()
            .map_err(io::Error::other)?;
        let bytes = bounded_response(response, 4096, "application/json")?;
        let result: Transcript = serde_json::from_slice(&bytes)
            .map_err(|_| invalid("Malformed transcription response"))?;
        let final_text = result.final_text.trim();
        if final_text.is_empty() || final_text.len() > 4096 || final_text.contains('\0') {
            return Err(invalid("Invalid or empty final transcript"));
        }
        Ok(final_text.to_owned())
    }

    pub(crate) fn synthesize(&self, text: &str) -> io::Result<Vec<u8>> {
        if !self.enabled {
            return Err(invalid("Voice is disabled"));
        }
        if text.trim().is_empty() || text.chars().count() > 2000 || text.len() > 6000 {
            return Err(invalid(
                "Synthesis text must contain 1-2000 characters and at most 6000 bytes",
            ));
        }
        if self.managed_tts {
            return Err(invalid(
                "Managed synthesis must use the daemon's Pocket worker",
            ));
        }
        let endpoint = self.tts.as_ref().unwrap();
        let response = client()?
            .post(endpoint.clone())
            .json(&serde_json::json!({"text": text, "voice": self.voice.as_ref().unwrap(), "speed": 1.0}))
            .send()
            .map_err(io::Error::other)?;
        let metrics = bounded_response(response, 4096, "application/json")?;
        let _: serde_json::Value = serde_json::from_slice(&metrics)
            .map_err(|_| invalid("Malformed synthesis response"))?;
        // Voice Lab keeps one shared generated WAV. Callers must serialize all synthesis on this service.
        let mut wav_url = endpoint.clone();
        wav_url.set_path("/api/generated.wav");
        let response = client()?.get(wav_url).send().map_err(io::Error::other)?;
        let wav = bounded_response(response, MAX_TTS_BYTES, "audio/wav")?;
        validate_wav(&wav, MAX_TTS_BYTES)?;
        Ok(wav)
    }
}

pub(crate) fn probe(path: &str) -> io::Result<String> {
    let mut wav = Vec::new();
    File::open(Path::new(path))?
        .take((MAX_WAV_BYTES + 1) as u64)
        .read_to_end(&mut wav)?;
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos() as u64;
    let transcript = crate::speech_ipc::transcribe(id.max(1), &wav)?;
    let generated =
        crate::speech_ipc::synthesize(id.max(1), 1, "Hello. This is a local voice probe.")?;
    Ok(format!(
        "Final transcript: {transcript}\nPocket TTS returned {} bytes of validated WAV; no audio was played or saved.",
        generated.len()
    ))
}

#[derive(Deserialize)]
struct Transcript {
    #[serde(rename = "final")]
    final_text: String,
}

fn client() -> io::Result<Client> {
    Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(io::Error::other)
}

fn bounded_response(
    response: reqwest::blocking::Response,
    max: usize,
    kind: &str,
) -> io::Result<Vec<u8>> {
    if !response.status().is_success() {
        return Err(io::Error::other(format!(
            "Voice service returned HTTP {}",
            response.status()
        )));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if content_type.split(';').next() != Some(kind) {
        return Err(invalid(format!(
            "Voice service returned unexpected content type: {content_type}"
        )));
    }
    let mut bytes = Vec::new();
    response.take((max + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(invalid("Voice response exceeds size limit"));
    }
    Ok(bytes)
}

pub(crate) fn validate_wav(wav: &[u8], max: usize) -> io::Result<(u16, u16, u32, u16, usize)> {
    if wav.len() < 44 || wav.len() > max || &wav[..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err(invalid("Invalid or oversized WAV"));
    }
    let riff_size = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
    if riff_size.checked_add(8) != Some(wav.len()) {
        return Err(invalid("WAV RIFF length mismatch"));
    }
    let mut offset = 12;
    let mut format = None;
    let mut data_bytes = None;
    while offset + 8 <= wav.len() {
        let size = u32::from_le_bytes(wav[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let start = offset + 8;
        let end = start
            .checked_add(size)
            .ok_or_else(|| invalid("Invalid WAV chunk size"))?;
        if end > wav.len() {
            return Err(invalid("WAV chunk exceeds file"));
        }
        match &wav[offset..offset + 4] {
            b"fmt " if size >= 16 => {
                let encoding = u16::from_le_bytes(wav[start..start + 2].try_into().unwrap());
                let channels = u16::from_le_bytes(wav[start + 2..start + 4].try_into().unwrap());
                let rate = u32::from_le_bytes(wav[start + 4..start + 8].try_into().unwrap());
                let bits = u16::from_le_bytes(wav[start + 14..start + 16].try_into().unwrap());
                format = Some((encoding, channels, rate, bits));
            }
            b"data" => data_bytes = Some(size),
            _ => {}
        }
        offset = end + (size % 2);
    }
    if format.is_none_or(|(encoding, channels, rate, bits)| {
        !matches!(
            (encoding, channels, bits),
            (1, 1, 16 | 24 | 32) | (3, 1, 32)
        ) || !(8_000..=48_000).contains(&rate)
    }) || data_bytes.is_none_or(|size| size == 0)
    {
        return Err(invalid("Unsupported or empty WAV format"));
    }
    let (encoding, channels, rate, bits) = format.unwrap();
    Ok((encoding, channels, rate, bits, data_bytes.unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn small_wav() -> Vec<u8> {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&38_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&16_000_u32.to_le_bytes());
        wav.extend_from_slice(&32_000_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&2_u32.to_le_bytes());
        wav.extend_from_slice(&0_i16.to_le_bytes());
        wav
    }

    fn configured(port: u16) -> VoiceConfig {
        VoiceConfig::try_from(VoiceSettings {
            enabled: true,
            stt_provider: Some("voice-lab".into()),
            stt_model: Some(STT_MODEL.into()),
            stt_device: Some("cpu".into()),
            stt_endpoint: Some(format!("http://127.0.0.1:{port}/api/transcribe")),
            tts_provider: Some("voice-lab".into()),
            tts_model: Some(TTS_MODEL.into()),
            tts_device: Some("cpu".into()),
            tts_endpoint: Some(format!("http://127.0.0.1:{port}/api/tts")),
            tts_voice: Some("alba".into()),
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn rejects_unsafe_routes_and_unsupported_runtime_choices() {
        for url in [
            "http://example.com:8765/api/transcribe",
            "https://127.0.0.1:8765/api/transcribe",
            "http://127.0.0.1/api/transcribe",
            "http://127.0.0.1:8765/api/transcribe?x=1",
            "http://127.0.0.1:8765/api/tts",
        ] {
            assert!(exact_url(url, "/api/transcribe").is_err(), "{url}");
        }
        let settings = VoiceSettings {
            enabled: true,
            stt_provider: Some("voice-lab".into()),
            stt_model: Some(STT_MODEL.into()),
            stt_device: Some("cpu".into()),
            stt_endpoint: Some("http://127.0.0.1:8765/api/transcribe".into()),
            tts_provider: Some("voice-lab".into()),
            tts_model: Some(TTS_MODEL.into()),
            tts_device: Some("cpu".into()),
            tts_endpoint: Some("http://127.0.0.1:8765/api/tts".into()),
            tts_voice: Some("alba".into()),
            ..Default::default()
        };
        assert!(VoiceConfig::try_from(settings).is_ok());
        let settings = VoiceSettings {
            tts_speed: Some(1.2),
            ..Default::default()
        };
        assert!(VoiceConfig::try_from(settings).is_err());

        let managed = VoiceConfig::try_from(VoiceSettings {
            enabled: true,
            stt_provider: Some("moonshine-native".into()),
            stt_model: Some(STT_MODEL.into()),
            stt_device: Some("cpu".into()),
            tts_provider: Some("pocket-native".into()),
            tts_model: Some(TTS_MODEL.into()),
            tts_device: Some("cpu".into()),
            tts_voice: Some("anna".into()),
            tts_speed: Some(1.0),
            ..Default::default()
        })
        .unwrap();
        assert!(managed.managed_tts());
        assert!(managed.synthesize("Hello").is_err());
    }

    #[test]
    fn disabled_voice_rejects_requests_without_network() {
        let voice = VoiceConfig::default();
        assert!(voice.capability_report().contains("disabled"));
        assert!(voice.transcribe(&[0; 44]).is_err());
        assert!(voice.synthesize("hello").is_err());
    }

    #[test]
    fn physical_hotkey_chord_is_explicit_and_validated() {
        assert_eq!(parse_hotkey("off").unwrap(), None);
        assert_eq!(
            parse_hotkey("Ctrl+Alt+keycode:74").unwrap(),
            Some(HotkeyBinding {
                keycode: 74,
                modifiers: 12
            })
        );
        assert_eq!(
            parse_hotkey("Super+Shift+keycode:255").unwrap(),
            Some(HotkeyBinding {
                keycode: 255,
                modifiers: 65
            })
        );
        for bad in [
            "Ctrl+Alt",
            "Ctrl+Ctrl+keycode:74",
            "keycode:7",
            "keycode:256",
            "Ctrl+Z",
            "keycode:74+keycode:75",
        ] {
            assert!(parse_hotkey(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_invalid_audio_before_network_and_reports_unavailable_service() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let voice = configured(port);
        let mut wav = small_wav();
        wav[24..28].copy_from_slice(&48_000_u32.to_le_bytes());
        assert!(
            voice
                .transcribe(&wav)
                .unwrap_err()
                .to_string()
                .contains("16 kHz")
        );
        assert!(voice.transcribe(&small_wav()).is_err());
        assert!(voice.synthesize("Hello").is_err());
    }
}
