use serde::Serialize;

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
                content: "You are Dope Agent, a helpful Linux AI assistant.".into(),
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
