mod provider;
mod request;

use std::sync::{Mutex, OnceLock};
use std::{error::Error, io};

use crate::config::AgentConfig;
use crate::context::agent_context::AgentContext;

pub(crate) fn ask(
    config: &AgentConfig,
    prompt: &str,
) -> Result<String, Box<dyn Error + Send + Sync>> {
    // Get access to our shared conversation
    let mut history = conversation()
        .lock()
        .map_err(|_| io::Error::other("AgentContext lock poisoned"))?;

    // Prepare previous messages plus the new prompt
    let messages = history.build_prompt(prompt, &config.budget)?;
    let body = request::build(
        &config.model,
        &messages,
        config.budget.reserved_output,
        false,
        &[],
    );
    let answer = match provider::complete(&config.endpoint, &body)? {
        provider::ProviderReply::Text(text) => text,

        provider::ProviderReply::ToolCalls(calls) => {
            if !calls.iter().all(|call| call.has_valid_shape()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Model returned malformed tool calls",
                )
                .into());
            }

            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "Model requested {} tool call(s), but execution is not implemented yet.",
                    calls.len()
                ),
            )
            .into());
        }
    };

    // Store the successful exchange in conversation memory
    history.append_exchange(prompt, &answer);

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
static CONVERSATION: OnceLock<Mutex<AgentContext>> = OnceLock::new();

fn conversation() -> &'static Mutex<AgentContext> {
    CONVERSATION.get_or_init(|| Mutex::new(AgentContext::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::context_budget::ContextBudget;
    use std::fs;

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

        // Simulate an explicit user authorization.
        let mut grant = crate::tools::read::ReadGrant::from_user_selection(&path).unwrap();

        // Simulate a structured tool call from the model.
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

        // Dispatch the tool and inspect its result.
        let result = dispatch_read(&call, &mut grant).unwrap();

        assert_eq!(result["role"], "tool");
        assert_eq!(result["tool_call_id"], "call_001");
        assert_eq!(result["content"], "Hello from the Rust tool!");

        // Execute one complete tool round.
        let messages = execute_read_round(std::slice::from_ref(&call), &mut grant).unwrap();

        // We expect the assistant request and tool result.
        assert_eq!(messages.len(), 2);

        assert_eq!(messages[0]["role"], "assistant");
        assert_eq!(messages[0]["tool_calls"][0]["id"], "call_001");

        assert_eq!(messages[1]["role"], "tool");
        assert_eq!(messages[1]["tool_call_id"], "call_001");
        assert_eq!(messages[1]["content"], "Hello from the Rust tool!");

        // An empty batch must be rejected.
        let error = execute_read_round(&[], &mut grant).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);

        fs::remove_file(path).unwrap();
    }
}
