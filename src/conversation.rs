use serde::Serialize;

const SYSTEM_PROMPT: &str = "You are Dope Agent, a helpful Linux AI assistant.";

#[derive(Clone, Serialize)]
pub(crate) struct ChatMessage {
    role: String,
    content: String,
}

pub(crate) struct Conversation {
    messages: Vec<ChatMessage>,
}

impl Conversation {
    pub(crate) fn new() -> Self {
        Self {
            messages: vec![ChatMessage {
                role: "system".into(),
                content: SYSTEM_PROMPT.into(),
            }],
        }
    }

    // Build the complete conversation including the latest prompt
    pub(crate) fn with_user(&self, prompt: &str) -> Vec<ChatMessage> {
        let mut messages = self.messages.clone();

        messages.push(ChatMessage {
            role: "user".into(),
            content: prompt.into(),
        });

        messages
    }

    // Save the user prompt and assistant response
    pub(crate) fn remember(&mut self, prompt: &str, answer: &str) {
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
    fn new_conversation_has_system_message() {
        let cv = Conversation::new();

        // Ensure there's at least 1 message
        assert_eq!(cv.messages.len(), 1);
        // First message must be a system role
        assert_eq!(cv.messages[0].role, "system");
        // First message prompt should be the system prompt
        assert_eq!(cv.messages[0].content, SYSTEM_PROMPT);
    }

    #[test]
    fn with_user_does_not_modify_history() {
        let cv = Conversation::new();
        let messages = cv.with_user("hello");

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
}
