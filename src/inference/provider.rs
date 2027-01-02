use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{self, BufReader, Read};
use std::time::{Duration, Instant};

pub(super) fn list_models(endpoint: &str) -> io::Result<Vec<String>> {
    let mut url = reqwest::Url::parse(endpoint).map_err(io::Error::other)?;
    let base = url
        .path()
        .strip_suffix("/chat/completions")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "No model list route"))?
        .to_owned();
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(io::Error::other)?;
    if base == "/v1" {
        url.set_path("/api/v1/models");
        // LM Studio's catalog also includes downloaded models. The menu must
        // contain only instances already loaded, so an empty list stays empty.
        return Ok(loaded_lm_studio_models(&model_list_json(&client, &url)?));
    }
    url.set_path(&format!("{base}/models"));
    let value = model_list_json(&client, &url)?;
    Ok(value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["id"].as_str())
        .filter(|id| valid_model_id(id))
        .take(20)
        .map(str::to_owned)
        .collect())
}

fn loaded_lm_studio_models(list: &Value) -> Vec<String> {
    list["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["type"] == "llm")
        .filter(|entry| {
            entry["loaded_instances"]
                .as_array()
                .is_some_and(|items| !items.is_empty())
        })
        .filter_map(|entry| entry["key"].as_str())
        .filter(|id| valid_model_id(id))
        .take(20)
        .map(str::to_owned)
        .collect()
}

/// Background inference may share a model only when this exact loaded LM
/// Studio instance reserves another request slot for an arriving question.
/// An absent or unfamiliar provider response leaves background work off.
pub(super) fn has_parallel_capacity(endpoint: &str, model: &str) -> bool {
    let Ok(mut url) = reqwest::Url::parse(endpoint) else {
        return false;
    };
    if url.scheme() != "http"
        || !matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
        || url.path() != "/v1/chat/completions"
        || url.query().is_some()
    {
        return false;
    }
    url.set_path("/api/v1/models");
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(2))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return false;
    };
    let Ok(list) = model_list_json(&client, &url) else {
        return false;
    };
    parallel_instance_in(&list, model)
}

fn parallel_instance_in(list: &Value, model: &str) -> bool {
    list["models"].as_array().is_some_and(|models| {
        models.iter().any(|entry| {
            entry["key"] == model
                && entry["loaded_instances"]
                    .as_array()
                    .is_some_and(|instances| {
                        instances.iter().any(|instance| {
                            instance["id"] == model
                                && instance["config"]["parallel"].as_u64().unwrap_or(0) >= 2
                        })
                    })
        })
    })
}

fn loaded_instance_in(list: &Value, model: &str) -> bool {
    list["models"].as_array().is_some_and(|models| {
        models.iter().any(|entry| {
            entry["key"] == model
                && entry["loaded_instances"]
                    .as_array()
                    .is_some_and(|instances| !instances.is_empty())
        })
    })
}

/// LM Studio's default local route can load an unloaded model on POST. Require
/// an already loaded instance before this app sends a request to that route.
fn require_loaded_default_model(endpoint: &str, body: &Value, timeout: Duration) -> io::Result<()> {
    // shortcut: custom LM Studio ports are not detected, extend this when
    // provider identity is available independently of the configured URL.
    if !matches!(
        endpoint,
        "http://127.0.0.1:1234/v1/chat/completions" | "http://localhost:1234/v1/chat/completions"
    ) {
        return Ok(());
    }
    let model = body["model"]
        .as_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Model ID is missing"))?;
    let client = reqwest::blocking::Client::builder()
        .timeout(timeout.min(Duration::from_secs(2)))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(io::Error::other)?;
    let mut url = reqwest::Url::parse(endpoint).map_err(io::Error::other)?;
    url.set_path("/api/v1/models");
    let list = model_list_json(&client, &url)
        .map_err(|error| io::Error::other(format!("Cannot verify loaded local model: {error}")))?;
    if loaded_instance_in(&list, model) {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("Configured local model '{model}' is not loaded; load it explicitly in LM Studio"),
    ))
}

fn valid_model_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control)
}

fn model_list_json(client: &reqwest::blocking::Client, url: &reqwest::Url) -> io::Result<Value> {
    let response = client
        .get(url.clone())
        .send()
        .map_err(io::Error::other)?
        .error_for_status()
        .map_err(io::Error::other)?;
    let mut bytes = Vec::new();
    response.take(65_537).read_to_end(&mut bytes)?;
    if bytes.len() > 65_536 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Model list is too large",
        ));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

#[derive(Debug)]
pub(super) struct OutputLimit;

impl std::fmt::Display for OutputLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "Model did not finish successfully: output token limit reached; no completed answer",
        )
    }
}

impl std::error::Error for OutputLimit {}

pub(super) fn output_limit() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, OutputLimit)
}

pub(super) fn is_output_limit(error: &(dyn std::error::Error + Send + Sync + 'static)) -> bool {
    error
        .downcast_ref::<io::Error>()
        .and_then(io::Error::get_ref)
        .is_some_and(|source| source.is::<OutputLimit>())
}

#[derive(Deserialize)]
pub(super) struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
pub(super) struct Choice {
    message: Message,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Message {
    content: Option<String>,

    #[serde(default)]
    tool_calls: Vec<ToolCall>,
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct ToolCall {
    id: String,

    #[serde(rename = "type")]
    kind: String,

    function: FunctionCall,
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct FunctionCall {
    name: String,
    arguments: String,
}

impl ToolCall {
    fn from_gemma(id: String, name: &str, arguments: String) -> Self {
        Self {
            id,
            kind: "function".to_owned(),
            function: FunctionCall {
                name: name.to_owned(),
                arguments,
            },
        }
    }

    pub(super) fn has_valid_shape(&self) -> bool {
        self.kind == "function"
            && !self.id.trim().is_empty()
            && self.id.len() <= 128
            && !self.function.name.trim().is_empty()
            && self.function.name.len() <= 32
            && serde_json::from_str::<Value>(&self.function.arguments)
                .is_ok_and(|args| args.is_object())
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    pub(super) fn name(&self) -> &str {
        &self.function.name
    }

    pub(super) fn arguments(&self) -> &str {
        &self.function.arguments
    }
}

#[derive(Deserialize)]
pub(super) enum ProviderReply {
    Text(String),
    ToolCalls(Vec<ToolCall>),
}

/// Transport completion is separate from whether the model's answer is valid.
/// A complete error response is settled; a cut-off request remains uncertain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TransportState {
    #[default]
    NotSent,
    InFlight,
    Settled,
}

pub(super) fn complete(
    endpoint: &str,
    body: &Value,
    round: usize,
    timeout: Duration,
    transport: &mut TransportState,
) -> Result<ProviderReply, Box<dyn std::error::Error + Send + Sync>> {
    let started = Instant::now();
    let timeout = timeout.min(Duration::from_secs(120));
    require_loaded_default_model(endpoint, body, timeout)?;
    let remaining = timeout.saturating_sub(started.elapsed());
    if remaining.is_zero() {
        return Err(
            io::Error::new(io::ErrorKind::TimedOut, "Model request deadline expired").into(),
        );
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(remaining)
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    *transport = TransportState::InFlight;
    let response = client.post(endpoint).json(body).send().map_err(|error| {
        if error.is_connect() {
            *transport = TransportState::NotSent;
        }
        let message = if error.is_connect() {
            "Cannot connect to the local model server"
        } else if error.is_timeout() {
            "Local model server timed out"
        } else {
            "Local model request failed"
        };
        io::Error::other(format!("{message}: {error}"))
    })?;
    let status = response.status();
    let mut bytes = Vec::new();
    response.take(65_537).read_to_end(&mut bytes)?;
    if bytes.len() > 65_536 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Local model response exceeds 64 KiB",
        )
        .into());
    }
    *transport = TransportState::Settled;
    if !status.is_success() {
        let detail =
            if status == reqwest::StatusCode::BAD_REQUEST && body["tool_choice"] == "required" {
                "; required tool_choice may be unsupported by this LM Studio engine"
            } else {
                ""
            };
        return Err(
            io::Error::other(format!("Local model server returned HTTP {status}{detail}")).into(),
        );
    }
    let response: Completion = serde_json::from_slice(&bytes).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Malformed local model response: {error}"),
        )
    })?;

    let choice = response
        .choices
        .into_iter()
        .next()
        .ok_or("Model returned no choices")?;

    match choice.finish_reason.as_deref() {
        Some("length") => return Err(output_limit().into()),
        Some("stop" | "tool_calls") | None => {}
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Model did not finish successfully",
            )
            .into());
        }
    }
    classify(choice.message, body, round)
}

fn classify(
    message: Message,
    body: &Value,
    round: usize,
) -> Result<ProviderReply, Box<dyn std::error::Error + Send + Sync>> {
    if !message.tool_calls.is_empty() {
        Ok(ProviderReply::ToolCalls(message.tool_calls))
    } else {
        match message.content {
            Some(text) if !text.trim().is_empty() => {
                let gemma = body["model"].as_str().is_some_and(|model| {
                    let model = model.to_ascii_lowercase();
                    model.contains("gemma-4") || model.contains("gemma4")
                });
                if gemma && let Some(calls) = parse_gemma_calls(&text, round)? {
                    if body["tools"].as_array().is_none_or(Vec::is_empty) {
                        return Err("Gemma requested a tool when none was enabled".into());
                    }
                    return Ok(ProviderReply::ToolCalls(calls));
                }
                Ok(ProviderReply::Text(text))
            }

            _ => Err("Model returned no text or tool calls".into()),
        }
    }
}

/// Build the same body that streaming transport sends, for byte budgeting.
pub(super) fn request_body(body: &Value, streaming: bool, reasoning_effort: Option<&str>) -> Value {
    if !streaming {
        return body.clone();
    }
    let mut request = body.clone();
    request["stream"] = Value::Bool(true);
    if body["tools"].as_array().is_none_or(Vec::is_empty)
        && let Some(effort) = reasoning_effort
    {
        request["reasoning_effort"] = Value::String(effort.to_owned());
    }
    request
}

/// Per-request transport limits and optional final admission hook. Only a
/// grounded image turn supplies the hook; ordinary text keeps its prior path.
pub(super) struct StreamControls<'a, 'b> {
    pub timeout: Duration,
    pub cancelled: Option<&'a std::sync::atomic::AtomicBool>,
    pub before_send: Option<&'b mut dyn FnMut() -> io::Result<()>>,
    pub transport: &'b mut TransportState,
}

pub(super) fn complete_stream(
    endpoint: &str,
    body: &Value,
    round: usize,
    reasoning_effort: Option<&str>,
    mut controls: StreamControls<'_, '_>,
    on_answer: &mut dyn FnMut(&str) -> io::Result<()>,
) -> Result<ProviderReply, Box<dyn std::error::Error + Send + Sync>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(controls.timeout.min(Duration::from_secs(120)))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let streaming_body = request_body(body, true, reasoning_effort);
    let request = client.post(endpoint).json(&streaming_body).build()?;
    require_loaded_default_model(endpoint, &streaming_body, controls.timeout)?;
    // The observation permission check belongs next to transport admission,
    // after JSON serialization and before the blocking HTTP call.
    if let Some(before_send) = controls.before_send.as_mut() {
        before_send()?;
    }
    *controls.transport = TransportState::InFlight;
    let response = client.execute(request).inspect_err(|error| {
        if error.is_connect() {
            *controls.transport = TransportState::NotSent;
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        let mut bytes = Vec::new();
        response.take(65_537).read_to_end(&mut bytes)?;
        if bytes.len() <= 65_536 {
            *controls.transport = TransportState::Settled;
        }
        return Err(
            io::Error::other(format!("Local model streaming returned HTTP {}", status)).into(),
        );
    }
    if response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_none_or(|value| !value.starts_with("text/event-stream"))
    {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Expected model SSE stream").into());
    }
    let mut done = false;
    let parsed = super::stream::decode(
        &mut BufReader::new(response),
        body["tools"].as_array().is_none_or(Vec::is_empty) && reasoning_effort == Some("none"),
        controls.cancelled,
        &mut done,
        on_answer,
    );
    if done {
        *controls.transport = TransportState::Settled;
    }
    let parsed = parsed?;
    classify(
        Message {
            content: parsed.content,
            tool_calls: parsed.tool_calls,
        },
        body,
        round,
    )
}

fn parse_gemma_calls(text: &str, round: usize) -> Result<Option<Vec<ToolCall>>, &'static str> {
    const START: &str = "<|tool_call>call:";
    const END: &str = "<tool_call|>";
    let mut rest = text.trim();
    if !rest.starts_with(START) {
        return if rest.contains("<|tool_call>") || rest.contains(END) {
            Err("Malformed Gemma tool call")
        } else {
            Ok(None)
        };
    }
    let mut calls = Vec::new();
    while let Some(after_start) = rest.strip_prefix(START) {
        let (call, tail) = after_start
            .split_once(END)
            .ok_or("Malformed Gemma tool call")?;
        let open = call.find('{').ok_or("Malformed Gemma tool call")?;
        let name = &call[..open];
        if name.is_empty()
            || name.len() > 32
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            || !call.ends_with('}')
        {
            return Err("Malformed Gemma tool call");
        }
        let args = &call[open..];
        let arguments = match serde_json::from_str::<Value>(args) {
            Ok(Value::Object(_)) => args.to_owned(),
            Ok(_) => return Err("Malformed Gemma tool arguments"),
            Err(_) => parse_gemma_native_args(args)?.to_string(),
        };
        calls.push(ToolCall::from_gemma(
            format!("gemma_{round}_{}", calls.len()),
            name,
            arguments,
        ));
        rest = tail.trim_start();
    }
    if !rest.is_empty() && rest != "<|tool_response>" && rest != "<turn|>" {
        return Err("Malformed Gemma tool call");
    }
    Ok(Some(calls))
}

fn parse_gemma_native_args(args: &str) -> Result<Value, &'static str> {
    let mut rest = args
        .strip_prefix('{')
        .and_then(|args| args.strip_suffix('}'))
        .ok_or("Malformed Gemma tool arguments")?
        .trim();
    let mut values = serde_json::Map::new();
    while !rest.is_empty() {
        let (key, value) = rest
            .split_once(':')
            .ok_or("Malformed Gemma tool arguments")?;
        let key = key.trim();
        if key.is_empty()
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            return Err("Malformed Gemma tool arguments");
        }
        let value = value.trim_start();
        let value = value
            .strip_prefix("<|\"|>")
            .ok_or("Malformed Gemma tool arguments")?;
        let (content, tail) = value
            .split_once("<|\"|>")
            .ok_or("Malformed Gemma tool arguments")?;
        if values
            .insert(key.to_owned(), Value::String(content.to_owned()))
            .is_some()
        {
            return Err("Malformed Gemma tool arguments");
        }
        rest = tail.trim_start();
        if rest.is_empty() {
            break;
        }
        rest = rest
            .strip_prefix(',')
            .ok_or("Malformed Gemma tool arguments")?
            .trim_start();
        if rest.is_empty() {
            return Err("Malformed Gemma tool arguments");
        }
    }
    Ok(Value::Object(values))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn parses_model_tool_call() {
        let json = r#"
    {
        "choices": [
            {
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [
                        {
                            "id": "call_001",
                            "type": "function",
                            "function": {
                                "name": "read",
                                "arguments": "{\"path\":\"README.md\"}"
                            }
                        }
                    ]
                },
                "finish_reason": "tool_calls"
            }
        ]
    }
    "#;

        // Convert the JSON into our Rust structs.
        let completion: Completion = serde_json::from_str(json).unwrap();

        // Get the first assistant response.
        let message = &completion.choices[0].message;

        // This response contains no ordinary text.
        assert_eq!(message.content, None);

        // The model requested exactly one tool.
        assert_eq!(message.tool_calls.len(), 1);

        // Inspect that tool request.
        let tool = &message.tool_calls[0];

        assert_eq!(tool.id, "call_001");
        assert_eq!(tool.kind, "function");
        assert_eq!(tool.function.name, "read");

        // Arguments are still a JSON-encoded String.
        assert_eq!(tool.function.arguments, r#"{"path":"README.md"}"#);
    }

    #[test]
    fn receieves_mock_provider_response() {
        // start a fake local http server
        // retrun a predefined json response
        // call complete() using the server's url
        // verify that the expected text is returned

        // Start a local tcp server
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();

        // Run our mock provider on another thread
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();

            // Receive the incoming HTTP request
            let mut buffer = [0_u8; 4096];
            let bytes_read = stream.read(&mut buffer).unwrap();

            assert!(bytes_read > 0);

            let body = r#"{
                    "choices": [
                        {
                            "message": {
                                "content": "Hello from the mock provider!"
                            }
                        }
                    ]
                }"#;

            let _: serde_json::Value = serde_json::from_str(body).unwrap();

            // Construct a valid HTTP response
            let response = format!(
                "HTTP/1.1 200 OK\r\n\
                Content-Type: application/json\r\n\
                Content-Length: {}\r\n\
                Connection: close\r\n\
                \r\n\
                {}",
                body.len(),
                body
            );

            stream.write_all(response.as_bytes()).unwrap();
        });

        // Point our real provider function at the fake server
        let endpoint = format!("http://{address}/v1/chat/completions");

        let request_body = serde_json::json!({
            "model": "test-model",
            "messages": {},
            "max_tokens": 128,
            "stream": false
        });

        let result = complete(
            &endpoint,
            &request_body,
            0,
            Duration::from_secs(120),
            &mut TransportState::NotSent,
        )
        .unwrap();

        // Verify the assistant response was extracted
        match result {
            ProviderReply::Text(text) => {
                assert_eq!(text, "Hello from the mock provider!");
            }

            ProviderReply::ToolCalls(_) => {
                panic!("Expected a text response, but received tool calls");
            }
        }
        server.join().unwrap();
    }

    #[test]
    fn parses_gemma_json_and_native_calls() {
        let screenshot = "<|tool_call>call:read{\"path\":\"/tmp/example.txt\"}<tool_call|>";
        let calls = parse_gemma_calls(screenshot, 0).unwrap().unwrap();
        assert_eq!(calls[0].id(), "gemma_0_0");
        assert_eq!(calls[0].name(), "read");
        assert_eq!(calls[0].arguments(), r#"{"path":"/tmp/example.txt"}"#);

        let native =
            "<|tool_call>call:inspect{topic:<|\"|>uptime<|\"|>}<tool_call|><|tool_response>";
        let calls = parse_gemma_calls(native, 1).unwrap().unwrap();
        assert_eq!(calls[0].id(), "gemma_1_0");
        assert_eq!(calls[0].arguments(), r#"{"topic":"uptime"}"#);
    }

    #[test]
    fn rejects_malformed_gemma_calls_and_leaves_prose_alone() {
        assert!(parse_gemma_calls("Hello", 0).unwrap().is_none());
        for text in [
            "I might use <|tool_call>call:read{}<tool_call|>",
            "<|tool_call>call:read{path:<|\"|>x<|\"|>} missing end",
            "<|tool_call>call:read{path:<|\"|>x<|\"|>,path:<|\"|>y<|\"|>}<tool_call|>",
            "<|tool_call>call:read{path:<|\"|>x<|\"|>}<tool_call|>extra text",
        ] {
            assert!(parse_gemma_calls(text, 0).is_err(), "{text}");
        }
    }

    #[test]
    fn background_capacity_requires_exact_loaded_model_with_two_slots() {
        let one = serde_json::json!({"models":[{"key":"exact", "loaded_instances":[
            {"id":"exact", "config":{"parallel":1}}
        ]}]});
        assert!(!parallel_instance_in(&one, "exact"));
        let two = serde_json::json!({"models":[{"key":"exact", "loaded_instances":[
            {"id":"exact", "config":{"parallel":2}}
        ]}]});
        assert!(parallel_instance_in(&two, "exact"));
        assert!(!parallel_instance_in(&two, "different"));
        assert!(!parallel_instance_in(
            &serde_json::json!({"models":[]}),
            "exact"
        ));
    }

    #[test]
    fn default_local_model_guard_requires_exact_loaded_instance() {
        let unloaded = serde_json::json!({"models":[{"key":"configured", "loaded_instances":[]}]});
        assert!(!loaded_instance_in(&unloaded, "configured"));
        let loaded = serde_json::json!({"models":[{"key":"configured", "loaded_instances":[{"id":"configured"}]}]});
        assert!(loaded_instance_in(&loaded, "configured"));
        assert!(!loaded_instance_in(&loaded, "different"));
        assert!(!loaded_instance_in(&serde_json::json!({}), "configured"));
    }

    #[test]
    fn model_menu_uses_only_loaded_lm_studio_llms_in_server_order() {
        let list = serde_json::json!({"models": [
            {"key": "downloaded", "type": "llm", "loaded_instances": []},
            {"key": "embedder", "type": "embedding", "loaded_instances": [{}]},
            {"key": "first", "type": "llm", "loaded_instances": [{}]},
            {"key": "second", "type": "llm", "loaded_instances": [{}]}
        ]});
        assert_eq!(loaded_lm_studio_models(&list), ["first", "second"]);
        assert!(loaded_lm_studio_models(&serde_json::json!({"models": []})).is_empty());
    }
}
