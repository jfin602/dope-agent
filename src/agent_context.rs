use serde::Serialize;

const SYSTEM_PROMPT: &str = "You are Dope Agent, a helpful Linux AI assistant.";

#[derive(Clone, Serialize)]
pub(crate) struct ChatMessage {
    role: String,
    content: String,
}

pub(crate) struct AgentContext {
    messages: Vec<ChatMessage>,
}

impl AgentContext {
    pub(crate) fn new() -> Self {
        Self {
            messages: vec![ChatMessage {
                role: "system".into(),
                content: SYSTEM_PROMPT.into(),
            }],
        }
    }

    // Build the complete WorkingContext including the latest prompt
    pub(crate) fn build_prompt(&self, prompt: &str) -> Vec<ChatMessage> {
        let mut messages = self.messages.clone();

        messages.push(ChatMessage {
            role: "user".into(),
            content: prompt.into(),
        });

        messages
    }

    // Save the user prompt and assistant response
    pub(crate) fn append_exchange(&mut self, prompt: &str, answer: &str) {
        self.messages.push(ChatMessage {
            role: "user".into(),
            content: prompt.into(),
        });

        self.messages.push(ChatMessage {
            role: "assistant".into(),
            content: answer.into(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_agent_context_has_system_message() {
        let cv = AgentContext::new();

        // Ensure there's at least 1 message
        assert_eq!(cv.messages.len(), 1);
        // First message must be a system role
        assert_eq!(cv.messages[0].role, "system");
        // First message prompt should be the system prompt
        assert_eq!(cv.messages[0].content, SYSTEM_PROMPT);
    }

    #[test]
    fn build_prompt_does_not_modify_history() {
        let cv = AgentContext::new();
        let messages = cv.build_prompt("hello");

        // at least 1 message
        assert_eq!(cv.messages.len(), 1);
        // returned length is 2
        assert_eq!(messages.len(), 2);
        // returned role is user
        assert_eq!(messages[1].role, "user");
        // returned content is hello
        assert_eq!(messages[1].content, "hello");
        // actual messages remains 1
        assert_eq!(cv.messages.len(), 1);
    }

    #[test]
    fn remember_stores_successful_exchange() {
        let mut cv = AgentContext::new();

        cv.append_exchange("What is Rust?", "A programming language.");

        // Write your assertions here.
        
    }
}
