mod provider;
mod request;

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::{error::Error, io};

use crate::config::AgentConfig;
use crate::context::agent_context::AgentContext;

pub(crate) fn ask(
    config: &AgentConfig,
    prompt: &str,
) -> Result<String, Box<dyn Error + Send + Sync>> {
    // Get access to our shared conversation
    let _turn_guard = TURN_LOCK
        .lock()
        .map_err(|_| io::Error::other("Agent turn lock poisoned"))?;

    let messages = {
        let history = conversation()
            .lock()
            .map_err(|_| io::Error::other("AgentContext lock poisoned"))?;

        history.build_prompt(prompt, &config.budget)?
    };

    // Build the request sent to LM Studio
    // Tools remain disabled until a trusted file grant is available
    let body = request::build(
        &config.model,
        &messages,
        config.budget.reserved_output,
        false,
        &[],
    );

    // Request a response from the local model.
    let answer = match provider::complete(&config.endpoint, &body)? {
        provider::ProviderReply::Text(text) => text,

        provider::ProviderReply::ToolCalls(calls) => {
            // Reject malformed tool calls
            if !calls.iter().all(|call| call.has_valid_shape()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Model returned malformed tool calls",
                )
                .into());
            }

            // Tool execution is not enabled through normal Ask yet.
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "Model requested {} tool call(s), but execution is not implemented yet.",
                    calls.len(),
                ),
            )
            .into());
        }
    };

    // Save the successful user/assistant exchange.
    // Reacquire the history lock only for this operation.
    conversation()
        .lock()
        .map_err(|_| io::Error::other("AgentContext lock poisoned"))?
        .append_exchange(prompt, &answer);

    Ok(answer)
}

pub(crate) fn ask_with_file(
    config: &AgentConfig,
    prompt: &str,
    selected_file: &Path,
) -> Result<String, Box<dyn Error + Send + Sync>> {
    let _turn_guard = TURN_LOCK
        .lock()
        .map_err(|_| io::Error::other("Agent turn lock poisoned"))?;

    let mut grant = crate::tools::read::ReadGrant::from_user_selection(selected_file)?;

    let messages = {
        let history = conversation()
            .lock()
            .map_err(|_| io::Error::other("AgentContext lock poisoned"))?;

        history.build_prompt(prompt, &config.budget)?
    };

    let answer = run_read_agent(config, &messages, &mut grant)?;

    // Save the successful user/assistant exchange.
    // Reacquire the history lock only for this operation.
    conversation()
        .lock()
        .map_err(|_| io::Error::other("AgentContext lock poisoned"))?
        .append_exchange(prompt, &answer);

    Ok(answer)
}

const MAX_TOOL_ROUNDS: usize = 4;

fn run_read_agent(
    config: &AgentConfig,
    messages: &[crate::context::agent_context::ChatMessage],
    grant: &mut crate::tools::read::ReadGrant,
) -> Result<String, Box<dyn Error + Send + Sync>> {
    let mut turn_messages = Vec::<serde_json::Value>::new();
    let mut completed_rounds = 0;

    loop {
        let body = request::build(
            &config.model,
            messages,
            config.budget.reserved_output,
            true,
            &turn_messages,
        );

        let available = config
            .budget
            .available_input()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;

        if serde_json::to_vec(&body)?.len() > available {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Agent tool context exceeds input budget",
            )
            .into());
        }

        match provider::complete(&config.endpoint, &body)? {
            provider::ProviderReply::Text(text) => {
                return Ok(text);
            }

            provider::ProviderReply::ToolCalls(calls) => {
                if completed_rounds >= MAX_TOOL_ROUNDS {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Maximum tool rounds exceeded",
                    )
                    .into());
                }

                let results = execute_read_round(&calls, grant)?;

                turn_messages.extend(results);
                completed_rounds += 1;
            }
        }
    }
}

fn execute_read_round(
    calls: &[provider::ToolCall],
    grant: &mut crate::tools::read::ReadGrant,
) -> io::Result<Vec<serde_json::Value>> {
    // Only support one tool call per round for now.
    if calls.len() != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected exactly one tool call",
        ));
    }

    // Execute the authorized tool.
    let result = dispatch_read(&calls[0], grant)?;

    // Preserve the assistant's original tool request.
    let assistant = request::assistant_tool_calls(calls);

    // Return both messages in the correct order.
    Ok(vec![assistant, result])
}

fn dispatch_read(
    call: &provider::ToolCall,
    grant: &mut crate::tools::read::ReadGrant,
) -> io::Result<serde_json::Value> {
    if !call.has_valid_shape() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Malformed tool call",
        ));
    }

    match call.name() {
        "read" => {
            let content = crate::tools::read::execute_read(grant, call.arguments(), 4096)?;

            Ok(request::tool_result(call.id(), &content))
        }

        _ => Err(io::Error::new(io::ErrorKind::Unsupported, "Unknown tool")),
    }
}

// Shared conversation state across daemon worker threads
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
    use std::net::TcpListener;
    use std::thread;
    use std::time::Duration;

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

                        if let Some((name, value)) = line.split_once(':') {
                            if name.eq_ignore_ascii_case("content-length") {
                                content_length = Some(value.trim().parse::<usize>().unwrap());
                            }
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
                    assert_eq!(tool["content"], "Dope Agent uses Rust.");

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
    fn dispatches_authorized_read_tool() {
        // Create a real temporary file.
        let filename = format!("dope-agent-dispatch-{}.txt", std::process::id());

        let path = std::env::temp_dir().join(&filename);

        fs::write(&path, "Hello from the Rust tool!").unwrap();

        // Simulate explicit user authorization.
        let mut grant = crate::tools::read::ReadGrant::from_user_selection(&path).unwrap();

        // Simulate a structured model tool call.
        let call: provider::ToolCall = serde_json::from_value(serde_json::json!({
            "id": "call_001",
            "type": "function",
            "function": {
                "name": "read",
                "arguments": serde_json::json!({
                    "path": filename
                }).to_string()
            }
        }))
        .unwrap();

        // Dispatch one tool call.
        let result = dispatch_read(&call, &mut grant).unwrap();

        assert_eq!(result["role"], "tool");
        assert_eq!(result["tool_call_id"], "call_001");
        assert_eq!(result["content"], "Hello from the Rust tool!");

        // Execute a complete tool round.
        let messages = execute_read_round(std::slice::from_ref(&call), &mut grant).unwrap();

        assert_eq!(messages.len(), 2);

        assert_eq!(messages[0]["role"], "assistant");
        assert_eq!(messages[0]["tool_calls"][0]["id"], "call_001");

        assert_eq!(messages[1]["role"], "tool");
        assert_eq!(messages[1]["tool_call_id"], "call_001");
        assert_eq!(messages[1]["content"], "Hello from the Rust tool!");

        // Empty batches must be rejected.
        let error = execute_read_round(&[], &mut grant).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);

        fs::remove_file(path).unwrap();
    }
}
