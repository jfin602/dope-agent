mod provider;
mod request;

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::{error::Error, io};

use crate::config::AgentConfig;
use crate::context::agent_context::{AgentContext, ChatMessage};
use crate::tools::read::ReadGrant;

type AgentResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

#[cfg(test)]
pub(crate) fn ask(config: &AgentConfig, prompt: &str) -> AgentResult<String> {
    ask_selected(config, prompt, None, None, &mut |_| Ok(false))
}

#[cfg(test)]
pub(crate) fn ask_with_file(
    config: &AgentConfig,
    prompt: &str,
    selected_file: &Path,
) -> AgentResult<String> {
    ask_selected(config, prompt, Some(selected_file), None, &mut |_| {
        Ok(false)
    })
}

pub(crate) fn ask_selected(
    config: &AgentConfig,
    prompt: &str,
    read_path: Option<&Path>,
    write_path: Option<&Path>,
    confirm: &mut dyn FnMut(&str) -> io::Result<bool>,
) -> AgentResult<String> {
    let _turn_guard = TURN_LOCK
        .lock()
        .map_err(|_| io::Error::other("Agent turn lock poisoned"))?;
    let mut grant = read_path.map(ReadGrant::from_user_selection).transpose()?;
    let mut selected_prompt = prompt.to_owned();
    if let Some(path) = read_path {
        selected_prompt.push_str(&format!(
            "\nSelected read file: {}",
            path.file_name()
                .and_then(|n| n.to_str())
                .ok_or("Invalid read filename")?
        ));
    }
    if let Some(path) = write_path {
        selected_prompt.push_str(&format!(
            "\nSelected write destination: {}",
            path.file_name()
                .and_then(|n| n.to_str())
                .ok_or("Invalid write filename")?
        ));
    }
    let (inspect_enabled, open_enabled) = tool_relevance(prompt);
    let tool_turn = grant.is_some() || write_path.is_some() || inspect_enabled || open_enabled;
    let messages = {
        let history = conversation()
            .lock()
            .map_err(|_| io::Error::other("AgentContext lock poisoned"))?;
        if tool_turn {
            history.build_tool_prompt(&selected_prompt, &config.budget)?
        } else {
            history.build_prompt(&selected_prompt, &config.budget)?
        }
    };
    let answer = run_agent(
        config, prompt, &messages, &mut grant, write_path, true, confirm,
    )?;
    let mut history = conversation()
        .lock()
        .map_err(|_| io::Error::other("AgentContext lock poisoned"))?;
    if tool_turn {
        history.append_tool_exchange(prompt, &answer);
    } else {
        history.append_exchange(prompt, &answer);
    }
    Ok(answer)
}

fn tool_relevance(prompt: &str) -> (bool, bool) {
    let lower = prompt.to_ascii_lowercase();
    let relevant = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    (
        relevant(&[
            "system",
            "computer",
            "memory",
            "ram",
            "cpu",
            "disk",
            "space",
            "uptime",
            "process",
            "status",
            "linux",
            "os details",
        ]),
        relevant(&["open", "launch", "visit", "browse", "website"]),
    )
}

const MAX_TOOL_ROUNDS: usize = 4;
const MAX_TOOL_CALLS: usize = 8;
const MAX_ARGUMENT_BYTES: usize = 8192;

enum CheckedCall {
    Read(String),
    Inspect(crate::tools::inspect::Topic),
    Open(crate::tools::open::Destination, String),
    Write(crate::tools::write::Proposal, String),
    WriteAlreadyDone,
}

fn run_agent(
    config: &AgentConfig,
    prompt: &str,
    messages: &[ChatMessage],
    grant: &mut Option<ReadGrant>,
    write_path: Option<&Path>,
    other_tools: bool,
    confirm: &mut dyn FnMut(&str) -> io::Result<bool>,
) -> AgentResult<String> {
    let (inspect_enabled, open_enabled) = if other_tools {
        tool_relevance(prompt)
    } else {
        (false, false)
    };
    let mut transcript = Vec::<serde_json::Value>::new();
    let mut seen_ids = HashSet::new();
    let mut rounds = 0;
    let mut calls_used = 0;
    let mut read_succeeded = false;
    let mut write_attempted = false;
    let mut action_outcomes = Vec::new();
    let mut action_failed = false;
    let run = (|| -> AgentResult<String> {
        loop {
            let mut enabled = Vec::new();
            if grant.is_some() && !read_succeeded {
                enabled.push("read");
            }
            let after_required_read = grant.is_none() || read_succeeded;
            if inspect_enabled && after_required_read {
                enabled.push("inspect");
            }
            if open_enabled && after_required_read {
                enabled.push("open");
            }
            if other_tools && after_required_read && write_path.is_some() {
                enabled.push("write");
            }
            let body = request::build_with_tools(
                &config.model,
                messages,
                config.budget.reserved_output,
                &enabled,
                grant.is_some() && !read_succeeded,
                &transcript,
            );
            let available = config
                .budget
                .available_input()
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
            if serde_json::to_vec(&body)?.len() > available {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Agent tool context exceeds input budget",
                )
                .into());
            }
            match provider::complete(&config.endpoint, &body, rounds)? {
                provider::ProviderReply::Text(text) => {
                    if grant.is_some() && !read_succeeded {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Model did not call the required read tool",
                        )
                        .into());
                    }
                    if action_failed {
                        return Ok(format!("Action outcomes: {}", action_outcomes.join("; ")));
                    }
                    if action_outcomes.is_empty() {
                        return Ok(text);
                    }
                    return Ok(format!(
                        "Verified actions: {}\n\n{text}",
                        action_outcomes.join("; ")
                    ));
                }
                provider::ProviderReply::ToolCalls(calls) => {
                    if rounds >= MAX_TOOL_ROUNDS
                        || calls_used + calls.len() > MAX_TOOL_CALLS
                        || calls.is_empty()
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Agent tool-call limit exceeded",
                        )
                        .into());
                    }
                    let mut checked = Vec::new();
                    let mut writes_in_round = 0;
                    for call in &calls {
                        if !call.has_valid_shape()
                            || call.arguments().len() > MAX_ARGUMENT_BYTES
                            || !seen_ids.insert(call.id().to_owned())
                        {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "Malformed, oversized or duplicate tool call",
                            )
                            .into());
                        }
                        if !enabled.contains(&call.name()) {
                            return Err(io::Error::new(
                                io::ErrorKind::PermissionDenied,
                                "Tool is not enabled for this request",
                            )
                            .into());
                        }
                        let item = match call.name() {
                            "read" => CheckedCall::Read(
                                grant
                                    .as_ref()
                                    .expect("read enabled")
                                    .authorize(call.arguments())?,
                            ),
                            "inspect" => CheckedCall::Inspect(crate::tools::inspect::parse(
                                call.arguments(),
                            )?),
                            "open" => {
                                let (target, summary) =
                                    crate::tools::open::validate(call.arguments())?;
                                CheckedCall::Open(target, summary)
                            }
                            "write" => {
                                if write_attempted || writes_in_round > 0 {
                                    CheckedCall::WriteAlreadyDone
                                } else {
                                    let (target, summary) = crate::tools::write::prepare(
                                        write_path.expect("write enabled"),
                                        call.arguments(),
                                    )?;
                                    writes_in_round += 1;
                                    CheckedCall::Write(target, summary)
                                }
                            }
                            _ => unreachable!(),
                        };
                        checked.push(item);
                    }
                    let mut results = Vec::new();
                    for (call, item) in calls.iter().zip(checked) {
                        let result = match item {
                            CheckedCall::Read(name) => {
                                let (content, truncated) = crate::tools::read::read_prefix(
                                    grant.as_mut().expect("read enabled"),
                                    &name,
                                    4096,
                                )?;
                                read_succeeded = true;
                                serde_json::json!({"ok":true,"text":content,"truncated":truncated})
                            }
                            CheckedCall::Inspect(topic) => {
                                serde_json::json!({"ok":true,"data":crate::tools::inspect::execute_topic(topic)?})
                            }
                            CheckedCall::Open(destination, summary) => {
                                if confirm(&summary)? {
                                    match crate::tools::open::execute(&destination) {
                                        Ok(message) => {
                                            serde_json::json!({"ok":true,"message":message})
                                        }
                                        Err(e) => {
                                            serde_json::json!({"ok":false,"error":e.to_string()})
                                        }
                                    }
                                } else {
                                    serde_json::json!({"ok":false,"error":"User denied or approval expired"})
                                }
                            }
                            CheckedCall::Write(proposal, summary) => {
                                write_attempted = true;
                                if confirm(&summary)? {
                                    match crate::tools::write::execute(proposal) {
                                        Ok(message) => {
                                            serde_json::json!({"ok":true,"message":message})
                                        }
                                        Err(e) => {
                                            serde_json::json!({"ok":false,"error":e.to_string()})
                                        }
                                    }
                                } else {
                                    serde_json::json!({"ok":false,"error":"User denied or approval expired"})
                                }
                            }
                            CheckedCall::WriteAlreadyDone => {
                                serde_json::json!({"ok":false,"error":"Only one write proposal is allowed per turn; no second write was executed"})
                            }
                        };
                        let content = result.to_string();
                        if matches!(call.name(), "open" | "write") {
                            let ok = result["ok"] == true;
                            action_failed |= !ok;
                            let detail = if ok {
                                &result["message"]
                            } else {
                                &result["error"]
                            };
                            action_outcomes.push(format!(
                                "{}: {}",
                                call.name(),
                                detail.as_str().unwrap_or("Unknown outcome")
                            ));
                        }
                        if content.len() > 8192 {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "Tool result exceeds 8192 bytes",
                            )
                            .into());
                        }
                        results.push(request::tool_result(call.id(), &content));
                    }
                    transcript.push(request::assistant_tool_calls(&calls));
                    transcript.extend(results);
                    calls_used += calls.len();
                    rounds += 1;
                }
            }
        }
    })();
    match run {
        Ok(text) => Ok(text),
        Err(error) if !action_outcomes.is_empty() => Ok(format!(
            "Action outcomes: {}; agent continuation failed: {error}",
            action_outcomes.join("; ")
        )),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
fn run_read_agent(
    config: &AgentConfig,
    messages: &[ChatMessage],
    grant: &mut ReadGrant,
) -> AgentResult<String> {
    let mut held = Some(ReadGrant::from_user_selection(grant.path())?);
    run_agent(
        config,
        "read",
        messages,
        &mut held,
        None,
        false,
        &mut |_| Ok(false),
    )
}

static TURN_LOCK: Mutex<()> = Mutex::new(());
static CONVERSATION: OnceLock<Mutex<AgentContext>> = OnceLock::new();

fn conversation() -> &'static Mutex<AgentContext> {
    CONVERSATION.get_or_init(|| Mutex::new(AgentContext::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::context_budget::ContextBudget;
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;
    use std::time::Duration;

    fn mock_request(stream: &mut TcpStream) -> serde_json::Value {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        let mut content_length = None;
        loop {
            line.clear();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                content_length = Some(value.trim().parse::<usize>().unwrap());
            }
        }
        let mut body = vec![0; content_length.unwrap()];
        reader.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    fn mock_response(stream: &mut TcpStream, status: &str, body: &str) {
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    }

    fn tool_call(name: &str, arguments: &str) -> serde_json::Value {
        serde_json::json!({
            "choices": [{"message": {"content": null, "tool_calls": [{
                "id": "call_001", "type": "function",
                "function": {"name": name, "arguments": arguments}
            }]}}]
        })
    }

    fn text_reply(text: &str) -> serde_json::Value {
        serde_json::json!({"choices": [{"message": {"content": text}}]})
    }

    fn test_config(listener: &TcpListener) -> AgentConfig {
        AgentConfig {
            model: "test-model".into(),
            endpoint: format!(
                "http://{}/v1/chat/completions",
                listener.local_addr().unwrap()
            ),
            budget: ContextBudget::new(65536, 512, 512),
        }
    }

    #[test]
    fn gemma_text_tool_call_completes_read_round_trip() {
        let filename = format!("dope-agent-gemma-{}.txt", std::process::id());
        let path = std::env::temp_dir().join(&filename);
        fs::write(&path, "Gemma read evidence").unwrap();
        let mut grant = crate::tools::read::ReadGrant::from_user_selection(&path).unwrap();
        let server_path = path.to_str().unwrap().to_owned();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut config = test_config(&listener);
        config.model = "google/gemma-4-26b-a4b-qat".into();
        let server = thread::spawn(move || {
            for round in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let body = mock_request(&mut stream);
                let reply = if round == 0 {
                    assert_eq!(body["tools"][0]["function"]["name"], "read");
                    text_reply(&format!(
                        "<|tool_call>call:read{{path:<|\"|>{server_path}<|\"|>}}<tool_call|><|tool_response>"
                    ))
                } else {
                    let messages = body["messages"].as_array().unwrap();
                    let assistant = &messages[messages.len() - 2];
                    let result = &messages[messages.len() - 1];
                    assert_eq!(assistant["tool_calls"][0]["id"], "gemma_0_0");
                    assert_eq!(result["tool_call_id"], "gemma_0_0");
                    assert_eq!(
                        serde_json::from_str::<serde_json::Value>(
                            result["content"].as_str().unwrap()
                        )
                        .unwrap()["text"],
                        "Gemma read evidence"
                    );
                    text_reply("The selected file says Gemma read evidence.")
                };
                mock_response(&mut stream, "200 OK", &reply.to_string());
            }
        });
        let context = AgentContext::new();
        let messages = context
            .build_prompt("Read the selected file", &config.budget)
            .unwrap();
        let answer = run_read_agent(&config, &messages, &mut grant).unwrap();
        assert_eq!(answer, "The selected file says Gemma read evidence.");
        server.join().unwrap();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn completes_read_agent_round_trip() {
        // Create a real file for the tool to read.
        let filename = format!("dope-agent-loop-{}.txt", std::process::id());

        let path = std::env::temp_dir().join(&filename);

        fs::write(&path, "Dope Agent uses Rust.").unwrap();

        let mut grant = crate::tools::read::ReadGrant::from_user_selection(&path).unwrap();

        // Start a mock LM Studio HTTP server.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();

        let server_filename = filename.clone();

        let server = thread::spawn(move || {
            // The agent should make exactly two model requests.
            for round in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();

                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();

                // Read the complete HTTP request, including its body.
                let request_body = {
                    let mut reader = BufReader::new(&mut stream);
                    let mut line = String::new();
                    let mut content_length = None;

                    loop {
                        line.clear();

                        let bytes = reader.read_line(&mut line).unwrap();
                        assert!(bytes > 0, "Incomplete HTTP headers");

                        if line == "\r\n" || line == "\n" {
                            break;
                        }

                        if let Some((name, value)) = line.split_once(':')
                            && name.eq_ignore_ascii_case("content-length")
                        {
                            content_length = Some(value.trim().parse::<usize>().unwrap());
                        }
                    }

                    let length = content_length.expect("Missing Content-Length");

                    let mut bytes = vec![0_u8; length];
                    reader.read_exact(&mut bytes).unwrap();

                    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
                };

                // Return a different model response for each round.
                let response = if round == 0 {
                    // First request must advertise our read tool.
                    assert_eq!(request_body["tools"][0]["function"]["name"], "read");

                    // Simulate the model requesting the authorized file.
                    serde_json::json!({
                        "choices": [{
                            "message": {
                                "role": "assistant",
                                "content": null,
                                "tool_calls": [{
                                    "id": "call_001",
                                    "type": "function",
                                    "function": {
                                        "name": "read",
                                        "arguments": serde_json::json!({
                                            "path": server_filename
                                        }).to_string()
                                    }
                                }]
                            }
                        }]
                    })
                } else {
                    // The second request must contain the tool exchange.
                    let messages = request_body["messages"].as_array().unwrap();

                    assert!(messages.len() >= 4);

                    let assistant = &messages[messages.len() - 2];
                    let tool = &messages[messages.len() - 1];

                    assert_eq!(assistant["role"], "assistant");

                    assert_eq!(assistant["tool_calls"][0]["id"], "call_001");

                    assert_eq!(tool["role"], "tool");
                    assert_eq!(tool["tool_call_id"], "call_001");
                    assert_eq!(
                        serde_json::from_str::<serde_json::Value>(
                            tool["content"].as_str().unwrap()
                        )
                        .unwrap()["text"],
                        "Dope Agent uses Rust."
                    );

                    // The model now supplies its final answer.
                    serde_json::json!({
                        "choices": [{
                            "message": {
                                "role": "assistant",
                                "content": "Dope Agent is written in Rust."
                            }
                        }]
                    })
                };

                // Send a valid HTTP response.
                let body = response.to_string();

                let http_response = format!(
                    "HTTP/1.1 200 OK\r\n\
                     Content-Type: application/json\r\n\
                     Content-Length: {}\r\n\
                     Connection: close\r\n\
                     \r\n\
                     {}",
                    body.len(),
                    body
                );

                stream.write_all(http_response.as_bytes()).unwrap();
            }
        });

        // Point the real inference code at our mock server.
        let config = AgentConfig {
            model: "test-model".into(),
            endpoint: format!("http://{address}/v1/chat/completions"),
            budget: ContextBudget::new(65536, 512, 512),
        };

        let context = AgentContext::new();

        let prompt = format!("Read {filename} and explain its contents.");

        let messages = context.build_prompt(&prompt, &config.budget).unwrap();

        // Run our actual agent loop.
        let answer = run_read_agent(&config, &messages, &mut grant).unwrap();

        assert_eq!(answer, "Dope Agent is written in Rust.");

        server.join().unwrap();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn file_changes_between_turns_are_read_again_without_old_file_answer() {
        let filename = format!("dope-agent-fresh-{}.txt", std::process::id());
        let path = std::env::temp_dir().join(&filename);
        fs::write(&path, "TEST_CODE=river-owl-4826").unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let server = thread::spawn(move || {
            for round in 0..4 {
                let (mut stream, _) = listener.accept().unwrap();
                let request = mock_request(&mut stream);
                let response = if round % 2 == 0 {
                    assert_eq!(request["tool_choice"], "required");
                    if round == 2 {
                        assert!(!request.to_string().contains("river-owl-4826"));
                    }
                    tool_call("read", &serde_json::json!({"path": filename}).to_string())
                } else {
                    assert!(request.get("tool_choice").is_none());
                    assert!(request.get("tools").is_none());
                    let messages = request["messages"].as_array().unwrap();
                    let assistant = &messages[messages.len() - 2];
                    let result = &messages[messages.len() - 1];
                    assert_eq!(assistant["tool_calls"][0]["id"], "call_001");
                    assert_eq!(result["tool_call_id"], "call_001");
                    let code = if round == 1 {
                        "river-owl-4826"
                    } else {
                        "river-owl-pepe69"
                    };
                    assert_eq!(
                        serde_json::from_str::<serde_json::Value>(
                            result["content"].as_str().unwrap()
                        )
                        .unwrap()["text"],
                        format!("TEST_CODE={code}")
                    );
                    if round == 3 {
                        assert!(!request.to_string().contains("river-owl-4826"));
                    }
                    text_reply(code)
                };
                mock_response(&mut stream, "200 OK", &response.to_string());
            }
        });

        let prompt = "Use the read tool and report the exact TEST_CODE.";
        assert_eq!(
            ask_with_file(&config, prompt, &path).unwrap(),
            "river-owl-4826"
        );
        fs::write(&path, "TEST_CODE=river-owl-pepe69").unwrap();
        assert_eq!(
            ask_with_file(&config, prompt, &path).unwrap(),
            "river-owl-pepe69"
        );
        server.join().unwrap();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn file_turn_rejects_text_without_read() {
        let path = std::env::temp_dir().join(format!("dope-agent-skip-{}.txt", std::process::id()));
        fs::write(&path, "private data").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = mock_request(&mut stream);
            assert_eq!(request["tool_choice"], "required");
            mock_response(
                &mut stream,
                "200 OK",
                &text_reply("I remember it").to_string(),
            );
        });
        let error = ask_with_file(&config, "Read it", &path).err().unwrap();
        assert!(
            error
                .to_string()
                .contains("did not call the required read tool")
        );
        server.join().unwrap();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn file_turn_rejects_invalid_tool_calls() {
        let path =
            std::env::temp_dir().join(format!("dope-agent-invalid-{}.txt", std::process::id()));
        fs::write(&path, "private data").unwrap();
        for (name, arguments) in [
            ("read", "not-json"),
            ("read", r#"{"path":"wrong.txt"}"#),
            ("unknown", r#"{"path":"wrong.txt"}"#),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let config = test_config(&listener);
            let response = tool_call(name, arguments);
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = mock_request(&mut stream);
                mock_response(&mut stream, "200 OK", &response.to_string());
            });
            assert!(ask_with_file(&config, "Read it", &path).is_err());
            server.join().unwrap();
        }
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn normal_ask_does_not_advertise_read() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = mock_request(&mut stream);
            assert!(request.get("tools").is_none());
            assert!(request.get("tool_choice").is_none());
            mock_response(&mut stream, "200 OK", &text_reply("Hello").to_string());
        });
        assert_eq!(ask(&config, "Hello").unwrap(), "Hello");
        server.join().unwrap();
    }

    #[test]
    fn file_turn_reports_provider_limitations_and_network_errors() {
        let path =
            std::env::temp_dir().join(format!("dope-agent-provider-{}.txt", std::process::id()));
        fs::write(&path, "private data").unwrap();
        for (status, body, expected) in [
            ("400 Bad Request", "{}", "tool_choice may be unsupported"),
            ("200 OK", "{}", "Malformed local model response"),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let config = test_config(&listener);
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = mock_request(&mut stream);
                mock_response(&mut stream, status, body);
            });
            let error = ask_with_file(&config, "Read it", &path).err().unwrap();
            assert!(error.to_string().contains(expected), "{error}");
            server.join().unwrap();
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        drop(listener);
        let error = ask_with_file(&config, "Read it", &path).err().unwrap();
        assert!(
            error
                .to_string()
                .contains("Cannot connect to the local model server")
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn ask_propagates_context_budget_error_before_request() {
        let config = AgentConfig {
            model: "test-model".into(),
            endpoint: "http://127.0.0.1:1/v1/chat/completions".into(),
            budget: ContextBudget::new(1, 0, 0),
        };

        let error = ask(&config, "Latest").err().unwrap();

        assert_eq!(
            error.downcast_ref::<io::Error>().unwrap().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn multi_round_inspection_keeps_matching_ids() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let server = thread::spawn(move || {
            for round in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let body = mock_request(&mut stream);
                let messages = body["messages"].as_array().unwrap();
                if round > 0 {
                    let result = &messages[messages.len() - 1];
                    let expected = if round == 1 { "memory" } else { "disk" };
                    let id = if round == 1 {
                        "call_memory"
                    } else {
                        "call_disk"
                    };
                    assert_eq!(result["tool_call_id"], id);
                    let content: serde_json::Value =
                        serde_json::from_str(result["content"].as_str().unwrap()).unwrap();
                    assert_eq!(content["data"]["topic"], expected);
                }
                let response = match round {
                    0 => {
                        serde_json::json!({"choices":[{"message":{"content":null,"tool_calls":[{"id":"call_memory","type":"function","function":{"name":"inspect","arguments":"{\"topic\":\"memory\"}"}}]}}]})
                    }
                    1 => {
                        serde_json::json!({"choices":[{"message":{"content":null,"tool_calls":[{"id":"call_disk","type":"function","function":{"name":"inspect","arguments":"{\"topic\":\"disk\"}"}}]}}]})
                    }
                    _ => text_reply("Observed memory and disk"),
                };
                mock_response(&mut stream, "200 OK", &response.to_string());
            }
        });
        let messages = AgentContext::new()
            .build_prompt("Check memory and disk", &config.budget)
            .unwrap();
        let answer = run_agent(
            &config,
            "Check memory and disk",
            &messages,
            &mut None,
            None,
            true,
            &mut |_| panic!("No approval expected"),
        )
        .unwrap();
        assert_eq!(answer, "Observed memory and disk");
        server.join().unwrap();
    }

    #[test]
    fn denied_write_has_no_side_effect_and_reports_failure_to_model() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let path = std::env::temp_dir().join(format!("dope-denied-{}.txt", std::process::id()));
        let server = thread::spawn(move || {
            for round in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let body = mock_request(&mut stream);
                let response = if round == 0 {
                    tool_call("write", r#"{"content":"private note"}"#)
                } else {
                    let result = body["messages"].as_array().unwrap().last().unwrap();
                    assert_eq!(result["tool_call_id"], "call_001");
                    let content: serde_json::Value =
                        serde_json::from_str(result["content"].as_str().unwrap()).unwrap();
                    assert_eq!(content["ok"], false);
                    text_reply("The note was not saved")
                };
                mock_response(&mut stream, "200 OK", &response.to_string());
            }
        });
        let messages = AgentContext::new()
            .build_prompt("Save a note", &config.budget)
            .unwrap();
        let mut approvals = 0;
        let answer = run_agent(
            &config,
            "Save a note",
            &messages,
            &mut None,
            Some(&path),
            true,
            &mut |summary| {
                approvals += 1;
                assert!(summary.contains("private note"));
                Ok(false)
            },
        )
        .unwrap();
        assert_eq!(approvals, 1);
        assert!(answer.contains("write: User denied or approval expired"));
        assert!(!path.exists());
        server.join().unwrap();
    }

    #[test]
    fn duplicate_write_proposals_execute_only_once() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let path = std::env::temp_dir().join(format!("dope-once-{}.txt", std::process::id()));
        let server = thread::spawn(move || {
            for round in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let body = mock_request(&mut stream);
                let response = if round == 0 {
                    serde_json::json!({"choices":[{"message":{"content":null,"tool_calls":[
                        {"id":"write_1","type":"function","function":{"name":"write","arguments":"{\"content\":\"first\"}"}},
                        {"id":"write_2","type":"function","function":{"name":"write","arguments":"{\"content\":\"second\"}"}}
                    ]}}]})
                } else {
                    let messages = body["messages"].as_array().unwrap();
                    let first: serde_json::Value = serde_json::from_str(
                        messages[messages.len() - 2]["content"].as_str().unwrap(),
                    )
                    .unwrap();
                    let second: serde_json::Value = serde_json::from_str(
                        messages[messages.len() - 1]["content"].as_str().unwrap(),
                    )
                    .unwrap();
                    assert_eq!(first["ok"], true);
                    assert_eq!(second["ok"], false);
                    assert_eq!(messages[messages.len() - 2]["tool_call_id"], "write_1");
                    assert_eq!(messages[messages.len() - 1]["tool_call_id"], "write_2");
                    text_reply("Only first was written")
                };
                mock_response(&mut stream, "200 OK", &response.to_string());
            }
        });
        let messages = AgentContext::new()
            .build_prompt("Write note", &config.budget)
            .unwrap();
        let mut approvals = 0;
        let answer = run_agent(
            &config,
            "Write note",
            &messages,
            &mut None,
            Some(&path),
            true,
            &mut |_| {
                approvals += 1;
                Ok(true)
            },
        )
        .unwrap();
        assert!(answer.contains("Wrote 5 bytes"));
        assert!(answer.contains("no second write was executed"));
        assert_eq!(approvals, 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), "first");
        fs::remove_file(path).unwrap();
        server.join().unwrap();
    }

    #[test]
    fn invalid_later_call_prevents_earlier_write() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let path = std::env::temp_dir().join(format!("dope-preflight-{}.txt", std::process::id()));
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = mock_request(&mut stream);
            let body = serde_json::json!({"choices":[{"message":{"content":null,"tool_calls":[
                {"id":"write_first","type":"function","function":{"name":"write","arguments":"{\"content\":\"never\"}"}},
                {"id":"unknown_second","type":"function","function":{"name":"shell","arguments":"{}"}}
            ]}}]});
            mock_response(&mut stream, "200 OK", &body.to_string());
        });
        let messages = AgentContext::new()
            .build_prompt("Write note", &config.budget)
            .unwrap();
        assert!(
            run_agent(
                &config,
                "Write note",
                &messages,
                &mut None,
                Some(&path),
                true,
                &mut |_| panic!("No approval expected")
            )
            .is_err()
        );
        assert!(!path.exists());
        server.join().unwrap();
    }

    #[test]
    fn repeated_call_id_is_rejected() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let server = thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = mock_request(&mut stream);
                mock_response(
                    &mut stream,
                    "200 OK",
                    &tool_call("inspect", r#"{"topic":"uptime"}"#).to_string(),
                );
            }
        });
        let messages = AgentContext::new()
            .build_prompt("Check system uptime", &config.budget)
            .unwrap();
        let error = run_agent(
            &config,
            "Check system uptime",
            &messages,
            &mut None,
            None,
            true,
            &mut |_| panic!("No approval expected"),
        )
        .err()
        .unwrap();
        assert!(error.to_string().contains("duplicate"));
        server.join().unwrap();
    }

    #[test]
    fn tool_round_limit_stops_fifth_call() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let server = thread::spawn(move || {
            for round in 0..5 {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = mock_request(&mut stream);
                let body = serde_json::json!({"choices":[{"message":{"content":null,"tool_calls":[{
                    "id":format!("call_{round}"),"type":"function","function":{"name":"inspect","arguments":"{\"topic\":\"uptime\"}"}
                }]}}]});
                mock_response(&mut stream, "200 OK", &body.to_string());
            }
        });
        let messages = AgentContext::new()
            .build_prompt("Check system uptime", &config.budget)
            .unwrap();
        let error = run_agent(
            &config,
            "Check system uptime",
            &messages,
            &mut None,
            None,
            true,
            &mut |_| panic!("No approval expected"),
        )
        .err()
        .unwrap();
        assert!(error.to_string().contains("limit"));
        server.join().unwrap();
    }
}
