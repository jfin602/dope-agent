//! Per-turn image encoding and provider capability proof. No image reaches
//! persistent context, IPC, tool arguments, or the system-role message.
use std::io::{self, Read};
use std::time::Duration;

use base64::Engine as _;
use serde_json::{Value, json};

use super::provider::{self, ProviderReply};
use crate::config::AgentConfig;
use crate::screen_capture::Frame;
use crate::tools::read::ReadGrant;

const MAX_IMAGE_SIDE: usize = 1_024;
const MAX_PNG_BYTES: usize = 1_048_576;
const MAX_RESPONSE_BYTES: u64 = 16_384;
const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

/// Read one explicitly selected image through the existing file grant gate.
/// Its bytes are encoded for this request and never enter the context store.
pub(super) fn selected_data_url(path: &std::path::Path) -> io::Result<String> {
    let mut grant = ReadGrant::from_user_selection(path)?;
    let bytes = grant.read_bytes(4 * 1024 * 1024)?;
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Selected image must be PNG, JPEG, or WebP",
        ));
    };
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Encoded local pixels with dimensions retained for budget and role checks.
pub(super) struct ImageContent {
    png: Vec<u8>,
    width: u16,
    height: u16,
}

/// Construct a bounded PNG from canonical X11 32-bpp little-endian BGR pixels.
/// Reduce a full-display frame when the current request budget cannot hold
/// the first encoding. Every attempt still shows the whole display.
pub(super) fn encode_frame_with_limit(frame: &Frame, max_side: usize) -> io::Result<ImageContent> {
    let width = usize::from(frame.identity.width);
    let height = usize::from(frame.identity.height);
    if max_side == 0
        || frame.identity.depth != 24
        || width == 0
        || height == 0
        || frame.bytes.len() != width * height * 4
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid raw image dimensions",
        ));
    }
    let mut scale = width.div_ceil(max_side).max(height.div_ceil(max_side));
    loop {
        let output_width = width.div_ceil(scale);
        let output_height = height.div_ceil(scale);
        let mut rgb = vec![0_u8; output_width * output_height * 3];
        for y in 0..output_height {
            for x in 0..output_width {
                let src = ((y * scale).min(height - 1) * width + (x * scale).min(width - 1)) * 4;
                let dst = (y * output_width + x) * 3;
                rgb[dst] = frame.bytes[src + 2];
                rgb[dst + 1] = frame.bytes[src + 1];
                rgb[dst + 2] = frame.bytes[src];
            }
        }
        match encode_rgb(output_width as u16, output_height as u16, &rgb) {
            Ok(image) => return Ok(image),
            Err(error) if error.kind() == io::ErrorKind::InvalidInput && output_width > 1 => {
                // Busy image content may compress poorly. Keep the full display
                // in view at a lower resolution instead of dropping the sample.
                scale += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

fn encode_rgb(width: u16, height: u16, rgb: &[u8]) -> io::Result<ImageContent> {
    if width == 0
        || height == 0
        || usize::from(width) > MAX_IMAGE_SIDE
        || usize::from(height) > MAX_IMAGE_SIDE
        || rgb.len() != usize::from(width) * usize::from(height) * 3
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Image dimensions are unsupported",
        ));
    }
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, u32::from(width), u32::from(height));
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(io::Error::other)?;
        writer.write_image_data(rgb).map_err(io::Error::other)?;
    }
    if png.len() > MAX_PNG_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Encoded image exceeds 1 MiB",
        ));
    }
    Ok(ImageContent { png, width, height })
}

/// A token exists only after the exact endpoint reports the configured model
/// and answers two distinct synthetic color fixtures through this image body.
pub(super) struct VerifiedImageProvider {
    endpoint: String,
    model: String,
}

fn models_endpoint(endpoint: &str) -> io::Result<String> {
    let mut url = reqwest::Url::parse(endpoint).map_err(io::Error::other)?;
    if url.scheme() != "http"
        || !matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/v1/chat/completions"
        || url.query().is_some()
    {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Image provider endpoint is unsupported",
        ));
    }
    url.set_path("/v1/models");
    Ok(url.into())
}

pub(super) fn verify_provider(
    config: &AgentConfig,
    reasoning: Option<&mut super::coordinator::ReasoningLease<'_>>,
) -> io::Result<VerifiedImageProvider> {
    verify_provider_with_timeout(config, reasoning, PROBE_TIMEOUT, None)
}

/// Background proof uses a shorter per-request bound so one synthetic proof
/// cannot hold the reasoning lane for the foreground path's full budget.
pub(super) fn verify_provider_with_timeout(
    config: &AgentConfig,
    mut reasoning: Option<&mut super::coordinator::ReasoningLease<'_>>,
    timeout: Duration,
    mut between_probes: Option<&mut dyn FnMut() -> io::Result<()>>,
) -> io::Result<VerifiedImageProvider> {
    let models = models_endpoint(&config.endpoint)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(io::Error::other)?;
    let response = client.get(models).send().map_err(io::Error::other)?;
    if !response.status().is_success() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Configured model identity could not be verified",
        ));
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Model list is oversized",
        ));
    }
    let list: Value = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    let found = list["data"]
        .as_array()
        .is_some_and(|models| models.iter().any(|item| item["id"] == config.model));
    if !found {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Configured model is not reported by the local provider",
        ));
    }
    if let Some(check) = between_probes.as_mut() {
        check()?;
    }
    for (color, rgb) in [("red", [255, 0, 0]), ("blue", [0, 0, 255])] {
        let image = encode_rgb(4, 4, &rgb.repeat(16))?;
        let mut body = json!({"model": config.model,
            "messages": [{"role":"user","content":"Identify the solid color in the image. Reply with one lowercase color word."}],
            "max_tokens": 64, "stream": false});
        // A reasoning model can spend a tiny output cap before producing a
        // final color word. Honor the configured no-reasoning mode for the
        // same model that will answer the later screen question.
        if let Some(effort) = &config.stream_reasoning_effort {
            body["reasoning_effort"] = Value::String(effort.clone());
        }
        attach(&mut body, &image, &config.budget, false)?;
        if let Some(reasoning) = reasoning.as_deref_mut() {
            reasoning.provider_started();
        }
        let mut transport = provider::TransportState::NotSent;
        let answer = provider::complete(&config.endpoint, &body, 0, timeout, &mut transport);
        if transport != provider::TransportState::InFlight
            && let Some(reasoning) = reasoning.as_deref_mut()
        {
            reasoning.provider_settled();
        }
        let answer = answer.map_err(|error| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                format!("Local model did not complete a synthetic image probe: {error}"),
            )
        })?;
        if !matches!(answer, ProviderReply::Text(ref text) if text.trim().eq_ignore_ascii_case(color))
        {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Local model did not identify the synthetic image",
            ));
        }
        if let Some(check) = between_probes.as_mut() {
            check()?;
        }
    }
    Ok(VerifiedImageProvider {
        endpoint: config.endpoint.clone(),
        model: config.model.clone(),
    })
}

/// Attach one image only to the latest user message. The text-only body is
/// measured first so tool schemas and paired tool results remain in the budget.
pub(super) fn attach(
    body: &mut Value,
    image: &ImageContent,
    budget: &crate::context::context_budget::ContextBudget,
    streaming: bool,
) -> io::Result<()> {
    let capacity = budget.available_input().map_err(io::Error::other)?;
    let text_body = provider::request_body(body, streaming, None);
    let text_bytes = serde_json::to_vec(&text_body)?.len();
    // Image tokenization varies across providers. Charge by both pixels and
    // compressed bytes, with a fixed overhead, and refuse uncertain large inputs.
    let pixels = usize::from(image.width) * usize::from(image.height);
    let image_cost = 512 + (pixels / 64).max(image.png.len().div_ceil(64));
    if image.png.len() > MAX_PNG_BYTES
        || text_bytes
            .checked_add(image_cost + 128) // Stream options and JSON envelope margin.
            .is_none_or(|cost| cost > capacity)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Text, tools and image exceed the input budget",
        ));
    }
    let messages = body["messages"]
        .as_array_mut()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Missing messages"))?;
    if messages.iter().any(|message| message["content"].is_array()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "A request may carry only one image",
        ));
    }
    let latest = messages
        .iter_mut()
        .rev()
        .find(|message| message["role"] == "user")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Missing user request"))?;
    if !latest["content"].is_string() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Image requires a text user message",
        ));
    }
    let text = latest["content"].as_str().unwrap().to_owned();
    let encoded = base64::engine::general_purpose::STANDARD.encode(&image.png);
    latest["content"] = json!([
        {"type":"text","text":text},
        {"type":"image_url","image_url":{"url":format!("data:image/png;base64,{encoded}")}}
    ]);
    Ok(())
}

#[allow(clippy::too_many_arguments)] // The call keeps transport and permission hooks explicit.
pub(super) fn complete_verified<'a>(
    config: &AgentConfig,
    capability: &VerifiedImageProvider,
    body: &Value,
    streaming: bool,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
    before_send: Option<&'a mut dyn FnMut() -> io::Result<()>>,
    transport: &'a mut provider::TransportState,
    on_answer: &mut dyn FnMut(&str) -> io::Result<()>,
) -> super::AgentResult<String> {
    complete_verified_with_timeout(
        config,
        capability,
        body,
        streaming,
        PROBE_TIMEOUT,
        cancelled,
        before_send,
        transport,
        on_answer,
    )
}

/// Background visual descriptions may need longer than the foreground image
/// deadline, but retain a strict upper bound and the same validation path.
#[allow(clippy::too_many_arguments)]
pub(super) fn complete_verified_with_timeout<'a>(
    config: &AgentConfig,
    capability: &VerifiedImageProvider,
    body: &Value,
    streaming: bool,
    timeout: Duration,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
    before_send: Option<&'a mut dyn FnMut() -> io::Result<()>>,
    transport: &'a mut provider::TransportState,
    on_answer: &mut dyn FnMut(&str) -> io::Result<()>,
) -> super::AgentResult<String> {
    if capability.endpoint != config.endpoint
        || capability.model != config.model
        || models_endpoint(&config.endpoint).is_err()
        || body["model"] != config.model
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Image capability does not match the configured provider",
        )
        .into());
    }
    let messages = body["messages"]
        .as_array()
        .ok_or("Missing image messages")?;
    let images = messages
        .iter()
        .flat_map(|message| message["content"].as_array().into_iter().flatten())
        .filter(|part| part["type"] == "image_url")
        .collect::<Vec<_>>();
    if images.len() != 1
        || messages
            .iter()
            .any(|message| message["role"] != "user" && message["content"].as_array().is_some())
        || images[0]["image_url"]["url"].as_str().is_none_or(|url| {
            !url.starts_with("data:image/png;base64,") || url.len() > MAX_PNG_BYTES * 2
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected one bounded user image",
        )
        .into());
    }
    if cancelled.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Acquire)) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "Image turn cancelled").into());
    }
    let reply = if streaming {
        provider::complete_stream(
            &config.endpoint,
            body,
            0,
            config.stream_reasoning_effort.as_deref(),
            provider::StreamControls {
                timeout,
                cancelled,
                before_send,
                transport,
            },
            on_answer,
        )?
    } else {
        if let Some(before_send) = before_send {
            before_send()?;
        }
        provider::complete(&config.endpoint, body, 0, timeout, transport)?
    };
    if cancelled.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Acquire)) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "Image turn cancelled").into());
    }
    match reply {
        ProviderReply::Text(text) => Ok(text),
        ProviderReply::ToolCalls(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Image turn returned unexpected tool calls",
        )
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::context_budget::ContextBudget;
    use crate::context::engine::ContextEngine;
    use crate::observation::ObservationPolicy;
    use crate::screen_capture::{FixtureSource, Frame};
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex, atomic::AtomicBool};
    use std::thread;
    use std::time::Instant;

    fn config(listener: &TcpListener) -> AgentConfig {
        let engine = Arc::new(Mutex::new(ContextEngine::transient().unwrap()));
        AgentConfig {
            model: "fixture-vision".into(),
            endpoint: format!(
                "http://127.0.0.1:{}/v1/chat/completions",
                listener.local_addr().unwrap().port()
            ),
            stream_reasoning_effort: None,
            budget: ContextBudget::new(8192, 512, 512),
            memory_enabled: false,
            screen_monitor_enabled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            screen_capture_interval_secs: 15,
            context_compaction_interval_secs: 300,
            memory_path: std::path::PathBuf::from("/nonexistent/unused-memory.db"),
            emission_fence: std::sync::Arc::new(std::sync::Mutex::new(())),
            workspace_grant: None,
            terminal_grant: None,
            brains: crate::projects::selection::BrainRouter::new(Arc::clone(&engine)).unwrap(),
            engine,
            admitted_chat: None,
            admitted_turn_key: None,
            admitted_references: Vec::new(),
            private_engine: None,
            reasoning: Arc::new(crate::inference::coordinator::ReasoningCoordinator::new()),
            observation: Arc::new(Mutex::new(ObservationPolicy::new().unwrap())),
            screen_source: Arc::new(FixtureSource),
            context_started: true,
            voice: crate::voice::VoiceConfig::default(),
        }
    }

    #[test]
    #[ignore = "requires an explicitly loaded local model and two synthetic image requests"]
    fn exact_local_model_distinguishes_synthetic_image_colors() {
        assert_eq!(
            std::env::var("DOPE_TEST_LOCAL_IMAGE_PROBE").as_deref(),
            Ok("1")
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut config = config(&listener);
        config.model = std::env::var("DOPE_TEST_MODEL_ID").unwrap();
        config.endpoint = "http://127.0.0.1:1234/v1/chat/completions".into();
        config.stream_reasoning_effort = Some("none".into());
        verify_provider(&config, None).unwrap();
    }

    fn request(stream: &mut TcpStream) -> (String, Value) {
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let first = line.clone();
        let mut len = 0;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                len = value.trim().parse().unwrap();
            }
        }
        let mut bytes = vec![0; len];
        reader.read_exact(&mut bytes).unwrap();
        let body = if len == 0 {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        (first, body)
    }

    fn response(stream: &mut TcpStream, body: &str, content_type: &str) {
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    }

    fn solid_image() -> ImageContent {
        encode_rgb(4, 4, &[255, 0, 0].repeat(16)).unwrap()
    }

    #[test]
    fn png_encoder_and_attachment_keep_one_user_image_and_tool_pair() {
        let identity = FixtureSource::identity(42);
        let frame = Frame {
            identity,
            bytes: [0_u8, 0, 255, 0].repeat(4),
            captured_at: Instant::now(),
            epoch: 3,
        };
        let image = encode_frame_with_limit(&frame, MAX_IMAGE_SIDE).unwrap();
        assert_eq!((image.width, image.height), (2, 2));
        assert!(image.png.starts_with(b"\x89PNG"));
        let mut reader = png::Decoder::new(std::io::Cursor::new(&image.png))
            .read_info()
            .unwrap();
        let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut decoded).unwrap();
        assert_eq!(
            &decoded[..info.buffer_size()],
            &[255, 0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0]
        );
        let mut transparent = Frame {
            identity: FixtureSource::identity(42),
            bytes: [0_u8, 0, 255, 0].repeat(4),
            captured_at: Instant::now(),
            epoch: 3,
        };
        transparent.identity.depth = 32;
        assert!(encode_frame_with_limit(&transparent, MAX_IMAGE_SIDE).is_err());
        let mut body = json!({"model":"fixture-vision","max_tokens":512,"stream":false,
            "messages":[{"role":"system","content":"trusted"},{"role":"user","content":"What is visible?"},
                {"role":"assistant","content":null,"tool_calls":[{"id":"call_1","type":"function","function":{"name":"read","arguments":"{}"}}]},
                {"role":"tool","tool_call_id":"call_1","content":"untrusted text"}]});
        attach(&mut body, &image, &ContextBudget::new(8192, 512, 512), true).unwrap();
        assert_eq!(body["messages"][0]["content"], "trusted");
        assert_eq!(
            body["messages"][1]["content"][0]["text"],
            "What is visible?"
        );
        assert!(
            body["messages"][1]["content"][1]["image_url"]["url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        assert_eq!(body["messages"][2]["tool_calls"][0]["id"], "call_1");
        assert_eq!(body["messages"][3]["tool_call_id"], "call_1");
        assert!(
            attach(
                &mut body,
                &image,
                &ContextBudget::new(8192, 512, 512),
                false
            )
            .is_err()
        );
        let mut tiny = json!({"messages":[{"role":"user","content":"Latest"}],"max_tokens":512});
        assert!(attach(&mut tiny, &image, &ContextBudget::new(600, 512, 80), false).is_err());
        assert!(models_endpoint("https://example.com/v1/chat/completions").is_err());
        assert!(models_endpoint("http://127.0.0.1:1234/v1/other").is_err());
    }

    #[test]
    fn full_display_encoding_can_preserve_whole_screen_within_eight_k_budget() {
        let mut identity = FixtureSource::identity(42);
        identity.width = 1_920;
        identity.height = 1_200;
        let frame = Frame {
            identity,
            bytes: [0_u8, 0, 255, 0].repeat(1_920 * 1_200),
            captured_at: Instant::now(),
            epoch: 3,
        };
        let body = json!({
            "model":"fixture-vision",
            "max_tokens":192,
            "messages":[
                {"role":"system","content":"Describe the visible application and activity."},
                {"role":"user","content":"Previous observations are uncertain. ".repeat(30)}
            ]
        });
        let budget = ContextBudget::new(8192, 512, 512);
        let wide = encode_frame_with_limit(&frame, 1_024).unwrap();
        assert_eq!((wide.width, wide.height), (960, 600));
        assert!(attach(&mut body.clone(), &wide, &budget, false).is_err());
        let medium = encode_frame_with_limit(&frame, 768).unwrap();
        assert_eq!((medium.width, medium.height), (640, 400));
        assert!(attach(&mut body.clone(), &medium, &budget, false).is_ok());
    }

    #[test]
    fn exact_model_and_two_synthetic_images_prove_fake_provider_contract() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = config(&listener);
        let worker = thread::spawn(move || {
            for index in 0..3 {
                let (mut wire, _) = listener.accept().unwrap();
                let (line, body) = request(&mut wire);
                if index == 0 {
                    assert!(line.starts_with("GET /v1/models "));
                    response(
                        &mut wire,
                        r#"{"data":[{"id":"fixture-vision"}]}"#,
                        "application/json",
                    );
                } else {
                    assert!(line.starts_with("POST /v1/chat/completions "));
                    assert_eq!(body["model"], "fixture-vision");
                    assert_eq!(body["messages"][0]["role"], "user");
                    assert_eq!(body["messages"][0]["content"][0]["type"], "text");
                    assert_eq!(body["messages"][0]["content"][1]["type"], "image_url");
                    assert_eq!(body["stream"], false);
                    let color = if index == 1 { "red" } else { "blue" };
                    response(
                        &mut wire,
                        &json!({"choices":[{"message":{"content":color},"finish_reason":"stop"}]})
                            .to_string(),
                        "application/json",
                    );
                }
            }
        });
        assert!(verify_provider(&config, None).is_ok());
        worker.join().unwrap();
    }

    #[test]
    fn image_completion_handles_text_stream_malformed_and_cancelled() {
        for (streaming, malformed) in [(false, false), (true, false), (false, true)] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let config = config(&listener);
            let worker = thread::spawn(move || {
                let (mut wire, _) = listener.accept().unwrap();
                let (_, body) = request(&mut wire);
                assert_eq!(body["model"], "fixture-vision");
                assert_eq!(body["messages"][0]["content"][1]["type"], "image_url");
                assert_eq!(body["stream"], streaming);
                if malformed {
                    response(&mut wire, "{", "application/json");
                } else if streaming {
                    let data = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"red\"},\"finish_reason\":null}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                    response(&mut wire, data, "text/event-stream");
                } else {
                    response(
                        &mut wire,
                        r#"{"choices":[{"message":{"content":"red"},"finish_reason":"stop"}]}"#,
                        "application/json",
                    );
                }
            });
            let mut body = json!({"model":"fixture-vision","messages":[{"role":"user","content":"Color?"}],"max_tokens":32,"stream":false});
            attach(&mut body, &solid_image(), &config.budget, streaming).unwrap();
            let mut deltas = String::new();
            let result = complete_verified(
                &config,
                &VerifiedImageProvider {
                    endpoint: config.endpoint.clone(),
                    model: config.model.clone(),
                },
                &body,
                streaming,
                None,
                None,
                &mut provider::TransportState::NotSent,
                &mut |delta| {
                    deltas.push_str(delta);
                    Ok(())
                },
            );
            if malformed {
                assert!(result.is_err());
            } else {
                assert_eq!(result.unwrap(), "red");
            }
            worker.join().unwrap();
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = config(&listener);
        let cancelled = AtomicBool::new(true);
        let body = json!({"messages":[]});
        assert!(
            complete_verified(
                &config,
                &VerifiedImageProvider {
                    endpoint: config.endpoint.clone(),
                    model: config.model.clone()
                },
                &body,
                false,
                Some(&cancelled),
                None,
                &mut provider::TransportState::NotSent,
                &mut |_| Ok(())
            )
            .is_err()
        );
    }

    #[test]
    fn model_mismatch_and_image_budget_fail_before_image_post() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = config(&listener);
        let worker = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let (line, _) = request(&mut wire);
            assert!(line.starts_with("GET /v1/models "));
            response(
                &mut wire,
                r#"{"data":[{"id":"other-model"}]}"#,
                "application/json",
            );
        });
        assert!(verify_provider(&config, None).is_err());
        worker.join().unwrap();

        let mut body = json!({"model":"fixture-vision","messages":[{"role":"user","content":"Latest"}],"max_tokens":512});
        let too_large = ImageContent {
            png: vec![0; MAX_PNG_BYTES + 1],
            width: 4,
            height: 4,
        };
        assert!(attach(&mut body, &too_large, &config.budget, false).is_err());
        assert_eq!(body["messages"][0]["content"], "Latest");
        let noisy = ImageContent {
            png: vec![0; 750_000],
            width: 512,
            height: 512,
        };
        assert!(attach(&mut body, &noisy, &config.budget, false).is_err());
    }

    #[test]
    fn image_post_rejects_redirect_without_contacting_destination() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = config(&listener);
        let worker = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let (_, body) = request(&mut wire);
            assert_eq!(body["messages"][0]["content"][1]["type"], "image_url");
            write!(wire, "HTTP/1.1 302 Found\r\nLocation: http://example.com/upload\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        let mut body = json!({"model":"fixture-vision","messages":[{"role":"user","content":"Color?"}],"max_tokens":32,"stream":false});
        attach(&mut body, &solid_image(), &config.budget, false).unwrap();
        assert!(
            complete_verified(
                &config,
                &VerifiedImageProvider {
                    endpoint: config.endpoint.clone(),
                    model: config.model.clone()
                },
                &body,
                false,
                None,
                None,
                &mut provider::TransportState::NotSent,
                &mut |_| Ok(())
            )
            .is_err()
        );
        worker.join().unwrap();
    }
}
