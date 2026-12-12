use super::provider::ToolCall;
use serde_json::{Value, json};

use crate::context::agent_context::ChatMessage;

pub(super) fn build(
    model: &str,
    messages: &[ChatMessage],
    reserved_output: usize,
    read_enabled: bool,
) -> Value {
    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_tokens": reserved_output,
        "stream": false
    });

    // Only advertise read when Rust has enabled it.
    if read_enabled {
        body["tools"] = json!([
            {
                "type": "function",
                "function": {
                    "name": "read",
                    "description": "Read a user-authorized text file",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "path": {
                                "type": "string",
                                "description": "Authorized filename"
                            }
                        },
                        "required": ["path"],
                        "additionalProperties": false
                    }
                }
            }
        ]);
    }

    body
}

pub(super) fn assistant_tool_calls(calls: &[ToolCall]) -> Value {
    json!({
        "role": "assistant",
        "content": null,
        "tool_calls": calls
    })
}

pub(super) fn tool_result(call_id: &str, content: &str) -> Value {
    json!({
        "role": "tool",
        "tool_call_id": call_id,
        "content": content
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::agent_context::AgentContext;
    use crate::context::context_budget::ContextBudget;

    #[test]
    fn builds_tool_result_message() {
        let message = tool_result("call_001", "Hello from Dope Agent!");

        assert_eq!(message["role"], "tool");
        assert_eq!(message["tool_call_id"], "call_001");
        assert_eq!(message["content"], "Hello from Dope Agent!");
    }

    #[test]
    fn builds_chat_completion_body_from_selected_messages() {
        let mut context = AgentContext::new();
        context.append_exchange("Earlier question", "Earlier answer");

        let messages = context
            .build_prompt("Latest question", &ContextBudget::new(8192, 512, 512))
            .unwrap();

        // Verify ordinary chat still works without tools.
        assert_eq!(
            build("configured-model", &messages, 1024, false),
            json!({
                "model": "configured-model",
                "messages": [
                    {"role": "system", "content": "You are Dope Agent, a helpful Linux AI assistant."},
                    {"role": "user", "content": "Earlier question"},
                    {"role": "assistant", "content": "Earlier answer"},
                    {"role": "user", "content": "Latest question"}
                ],
                "max_tokens": 1024,
                "stream": false
            })
        );

        // Disabled tools must not appear in the request.
        assert!(
            build("test-model", &messages, 512, false)
                .get("tools")
                .is_none()
        );

        // When enabled, the read tool must be advertised.
        let enabled = build("test-model", &messages, 512, true);

        assert_eq!(enabled["tools"][0]["function"]["name"], "read");

        assert_eq!(
            enabled["tools"][0]["function"]["parameters"]["required"][0],
            "path"
        );
    }

    #[test]
    fn builds_assistant_tool_call_message() {
        let calls: Vec<ToolCall> = serde_json::from_value(json!([
            {
                "id": "call_001",
                "type": "function",
                "function": {
                    "name": "read",
                    "arguments": "{\"path\":\"README.md\"}"
                }
            }
        ]))
        .unwrap();

        let message = assistant_tool_calls(&calls);

        assert_eq!(message["role"], "assistant");
        assert!(message["content"].is_null());
        assert_eq!(message["tool_calls"][0]["id"], "call_001");
        assert_eq!(message["tool_calls"][0]["function"]["name"], "read");
    }
}
