use serde_json::{Value, json};

use crate::context::agent_context::ChatMessage;

pub(super) fn build(model: &str, messages: &[ChatMessage], reserved_output: usize) -> Value {
    json!({
        "model": model,
        "messages": messages,
        "max_tokens": reserved_output,
        "stream": false
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::agent_context::AgentContext;
    use crate::context::context_budget::ContextBudget;

    #[test]
    fn builds_chat_completion_body_from_selected_messages() {
        let mut context = AgentContext::new();
        context.append_exchange("Earlier question", "Earlier answer");
        let messages = context
            .build_prompt("Latest question", &ContextBudget::new(8192, 512, 512))
            .unwrap();

        assert_eq!(
            build("configured-model", &messages, 1024),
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
    }
}
