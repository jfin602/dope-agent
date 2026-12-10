use serde::Serialize;

const SYSTEM_PROMPT: &str = "You are Dope Agent, a helpful Linux AI assistant.";
const MAX_RECENT_EXCHANGES: usize = 5;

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

        // If messages is over 5 exchanges or 10 chatmessages
        if self.messages.len() > 1 + (2 * MAX_RECENT_EXCHANGES) {
            self.messages.drain(1..3); // Removes the oldest 2 messages
        }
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
    fn append_exchange_preserves_message_order() {
        let mut cv = AgentContext::new();

        // cv should already have the system message
        // this adds a user message and a model response.
        // for a total of 3 mock messages
        cv.append_exchange("What is Rust?", "A programming language.");

        // Correct length
        assert_eq!(cv.messages.len(), 3);
        // Ensure system prompt is first
        assert_eq!(cv.messages[0].role, "system");
        // Ensure user message is next
        assert_eq!(cv.messages[1].role, "user");
        // Ensure prompt matches
        assert_eq!(cv.messages[1].content, "What is Rust?");
        // last message should be agent
        assert_eq!(cv.messages[2].role, "assistant");
        // last message should match
        assert_eq!(cv.messages[2].content, "A programming language.");
    }

    #[test]
    fn working_history_keeps_five_recent_exchanges() {
        let mut cv = AgentContext::new();

        let mut i = 0;
        while i < MAX_RECENT_EXCHANGES + 1 {
            cv.append_exchange("What is Rust?", "A programming language.");
            i += 1;
        }

        // The correct message count is maintained: MAX_RECENT_EXCHANGES*2+1
        assert_eq!(cv.messages.len(), (MAX_RECENT_EXCHANGES * 2) + 1); // The +1 is for the system prompt
        // Starts with system prompt
        assert_eq!(cv.messages[0].role, "system");
        // IS system prompt
        assert_eq!(cv.messages[0].content, SYSTEM_PROMPT);
        // Second to last is user
        assert_eq!(cv.messages[3].role, "user");
        // Second to last matches
        assert_eq!(cv.messages[3].content, "What is Rust?");
        // Last message should be an assistant
        assert_eq!(cv.messages[4].role, "assistant");
        // Last message should match
        assert_eq!(cv.messages[4].content, "A programming language.");
    }
}
