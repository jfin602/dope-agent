use serde::Serialize;

use crate::context::context_budget::ContextBudget;
use std::io;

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
    pub(crate) fn build_prompt(
        &self,
        prompt: &str,
        budget: &ContextBudget,
    ) -> io::Result<Vec<ChatMessage>> {
        // Calculate available input capacity
        let available = budget
            .available_input()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;

        // Calculate the required system message cost
        let system_tokens = ContextBudget::estimate_message_tokens("system", SYSTEM_PROMPT);
        // Calculate the latest user message cost
        let user_tokens = ContextBudget::estimate_message_tokens("user", prompt);
        // Combine required token estimates
        let required_tokens = system_tokens.saturating_add(user_tokens);

        // Reject requests that cannot fit
        if required_tokens > available {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "System prompt and user message exceed context budget",
            ));
        }

        let mut remaining = available - required_tokens;
        let mut selected = Vec::new();

        for exchange in self.messages[1..].chunks_exact(2).rev() {
            let user_message = &exchange[0];
            let assistant_message = &exchange[1];

            let user_tokens =
                ContextBudget::estimate_message_tokens(&user_message.role, &user_message.content);
            let assitant_tokens = ContextBudget::estimate_message_tokens(
                &assistant_message.role,
                &assistant_message.content,
            );

            let exchange_tokens = user_tokens.saturating_add(assitant_tokens);

            if exchange_tokens > remaining {
                break;
            }

            remaining -= exchange_tokens;
            selected.push(exchange);
        }
        selected.reverse();

        // Build the prompt from existing history
        let mut messages = self.messages.clone();

        messages.push(ChatMessage {
            role: "user".into(),
            content: prompt.into(),
        });

        Ok(messages)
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
        let budget = ContextBudget::new(8192, 512, 512);
        let messages = cv.build_prompt("hello", &budget).unwrap();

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
