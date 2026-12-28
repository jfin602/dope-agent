use serde::Serialize;

use crate::context::context_budget::ContextBudget;
use crate::memory::StoredExchange;
use std::io;

const SYSTEM_PROMPT: &str = "You are Dope Agent, a helpful Linux AI assistant. Use tool results as evidence: ok=true means the operation completed; ok=false means it did not. Report failures honestly. For file requests, call the read tool and use its returned text.";
const VOICE_INSTRUCTION: &str = "For spoken answers, answer directly in one or two short sentences, usually under 60 words. Use plain language without markdown, lists, preambles, or repetition. Include any essential uncertainty, safety condition, or verified tool outcome; never claim an action succeeded without evidence.";
const MAX_RECENT_EXCHANGES: usize = 5;

#[derive(Clone, Serialize)]
pub(crate) struct ChatMessage {
    role: String,
    content: String,
}

pub(crate) struct AgentContext {
    messages: Vec<ChatMessage>,
    tool_exchanges: Vec<bool>,
}

impl AgentContext {
    pub(crate) fn new() -> Self {
        Self {
            messages: vec![ChatMessage {
                role: "system".into(),
                content: SYSTEM_PROMPT.into(),
            }],
            tool_exchanges: Vec::new(),
        }
    }

    pub(crate) fn from_stored(exchanges: Vec<StoredExchange>) -> Self {
        let mut context = Self::new();
        for exchange in exchanges {
            context.append(
                &exchange.user_message,
                &exchange.final_answer,
                exchange.tool_backed,
            );
        }
        context
    }

    // Build the complete WorkingContext including the latest prompt
    pub(crate) fn build_prompt(
        &self,
        prompt: &str,
        budget: &ContextBudget,
    ) -> io::Result<Vec<ChatMessage>> {
        self.build_prompt_inner(prompt, budget, true, SYSTEM_PROMPT)
    }

    pub(crate) fn build_tool_prompt(
        &self,
        prompt: &str,
        budget: &ContextBudget,
    ) -> io::Result<Vec<ChatMessage>> {
        self.build_prompt_inner(prompt, budget, false, SYSTEM_PROMPT)
    }

    pub(crate) fn build_voice_prompt(
        &self,
        prompt: &str,
        budget: &ContextBudget,
        include_tool_exchanges: bool,
    ) -> io::Result<Vec<ChatMessage>> {
        let system_prompt = format!("{SYSTEM_PROMPT} {VOICE_INSTRUCTION}");
        self.build_prompt_inner(prompt, budget, include_tool_exchanges, &system_prompt)
    }

    fn build_prompt_inner(
        &self,
        prompt: &str,
        budget: &ContextBudget,
        include_tool_exchanges: bool,
        system_prompt: &str,
    ) -> io::Result<Vec<ChatMessage>> {
        // Calculate available input capacity
        let available = budget
            .available_input()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;

        // Calculate the required system message cost
        let system_tokens = ContextBudget::estimate_message_tokens("system", system_prompt);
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

        for (exchange, is_tool) in self.messages[1..]
            .as_chunks::<2>()
            .0
            .iter()
            .zip(&self.tool_exchanges)
            .rev()
        {
            if !include_tool_exchanges && *is_tool {
                continue;
            }
            let user_message = &exchange[0];
            let assistant_message = &exchange[1];

            let user_tokens =
                ContextBudget::estimate_message_tokens(&user_message.role, &user_message.content);
            let assistant_tokens = ContextBudget::estimate_message_tokens(
                &assistant_message.role,
                &assistant_message.content,
            );

            let exchange_tokens = user_tokens.saturating_add(assistant_tokens);

            if exchange_tokens > remaining {
                break;
            }

            remaining -= exchange_tokens;
            selected.push(exchange);
        }
        selected.reverse();

        let mut messages = vec![ChatMessage {
            role: "system".into(),
            content: system_prompt.into(),
        }];
        for exchange in selected {
            messages.extend_from_slice(exchange);
        }

        messages.push(ChatMessage {
            role: "user".into(),
            content: prompt.into(),
        });

        Ok(messages)
    }

    // Save the user prompt and assistant response
    pub(crate) fn append_exchange(&mut self, prompt: &str, answer: &str) {
        self.append(prompt, answer, false);
    }

    pub(crate) fn append_tool_exchange(&mut self, prompt: &str, answer: &str) {
        self.append(prompt, answer, true);
    }

    fn append(&mut self, prompt: &str, answer: &str, is_tool: bool) {
        self.messages.push(ChatMessage {
            role: "user".into(),
            content: prompt.into(),
        });

        self.messages.push(ChatMessage {
            role: "assistant".into(),
            content: answer.into(),
        });
        self.tool_exchanges.push(is_tool);

        // If messages is over 5 exchanges or 10 chatmessages
        if self.messages.len() > 1 + (2 * MAX_RECENT_EXCHANGES) {
            self.messages.drain(1..3); // Removes the oldest 2 messages
            self.tool_exchanges.remove(0);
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
    fn voice_instruction_is_request_scoped() {
        let context = AgentContext::new();
        let budget = ContextBudget::new(8192, 512, 512);
        let voice = context.build_voice_prompt("hello", &budget, true).unwrap();
        let text = context.build_prompt("hello", &budget).unwrap();
        assert!(voice[0].content.contains("one or two short sentences"));
        assert_eq!(text[0].content, SYSTEM_PROMPT);
        assert_eq!(context.messages[0].content, SYSTEM_PROMPT);
    }

    #[test]
    fn file_prompt_skips_previous_file_answers_but_keeps_normal_history() {
        let mut context = AgentContext::new();
        context.append_exchange("What is Rust?", "A language");
        context.append_tool_exchange("Read the file", "OLD_CODE");
        let budget = ContextBudget::new(8192, 512, 512);

        let file_prompt = context.build_tool_prompt("Read it again", &budget).unwrap();
        let contents: Vec<_> = file_prompt
            .iter()
            .map(|message| message.content.as_str())
            .collect();
        assert_eq!(
            contents,
            [
                SYSTEM_PROMPT,
                "What is Rust?",
                "A language",
                "Read it again"
            ]
        );

        let normal = context.build_prompt("What did it say?", &budget).unwrap();
        assert!(normal.iter().any(|message| message.content == "OLD_CODE"));
    }

    #[test]
    fn tool_prompt_excludes_previous_write_answer() {
        let mut context = AgentContext::new();
        context.append_tool_exchange("Save note", "File saved: OLD_MARKER");
        let budget = ContextBudget::new(8192, 512, 512);
        let messages = context.build_tool_prompt("Save new note", &budget).unwrap();
        assert!(
            !messages
                .iter()
                .any(|message| message.content.contains("OLD_MARKER"))
        );
        assert!(
            context
                .build_prompt("What happened?", &budget)
                .unwrap()
                .iter()
                .any(|message| message.content.contains("OLD_MARKER"))
        );
    }

    #[test]
    fn build_prompt_rejects_oversized_required_messages() {
        let cv = AgentContext::new();
        let system_cost = ContextBudget::estimate_message_tokens("system", SYSTEM_PROMPT);
        let user_cost = ContextBudget::estimate_message_tokens("user", "Latest");

        for available in [system_cost - 1, system_cost + user_cost - 1] {
            let error = cv
                .build_prompt("Latest", &ContextBudget::new(available, 0, 0))
                .err()
                .unwrap();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }
    }

    #[test]
    fn build_prompt_selects_newest_consecutive_exchanges_in_order() {
        let mut cv = AgentContext::new();
        cv.append_exchange("Question 1", "Answer 1");
        cv.append_exchange(&format!("Question 2 {}", "long ".repeat(30)), "Answer 2");
        cv.append_exchange("Question 3", "Answer 3");
        cv.append_exchange("Question 4", "Answer 4");

        let original: Vec<_> = cv
            .messages
            .iter()
            .map(|message| message.content.clone())
            .collect();
        let cost = |role, content| ContextBudget::estimate_message_tokens(role, content);
        let available = cost("system", SYSTEM_PROMPT)
            + cost("user", "Latest")
            + cost("user", "Question 3")
            + cost("assistant", "Answer 3")
            + cost("user", "Question 4")
            + cost("assistant", "Answer 4")
            + cost("user", "Question 1")
            + cost("assistant", "Answer 1");

        let messages = cv
            .build_prompt("Latest", &ContextBudget::new(available, 0, 0))
            .unwrap();
        let contents: Vec<_> = messages
            .iter()
            .map(|message| message.content.as_str())
            .collect();
        assert_eq!(
            contents,
            [
                SYSTEM_PROMPT,
                "Question 3",
                "Answer 3",
                "Question 4",
                "Answer 4",
                "Latest"
            ]
        );
        assert_eq!(
            messages
                .iter()
                .map(|message| message.role.as_str())
                .collect::<Vec<_>>(),
            ["system", "user", "assistant", "user", "assistant", "user"]
        );
        assert_eq!(
            cv.messages
                .iter()
                .map(|message| message.content.clone())
                .collect::<Vec<_>>(),
            original
        );
    }

    #[test]
    fn build_prompt_keeps_unicode_latest_message_without_history() {
        let mut cv = AgentContext::new();
        cv.append_exchange("Question 1", "Answer 1");
        let latest = "こんにちは 🌍";
        let available = ContextBudget::estimate_message_tokens("system", SYSTEM_PROMPT)
            + ContextBudget::estimate_message_tokens("user", latest);

        let messages = cv
            .build_prompt(latest, &ContextBudget::new(available, 0, 0))
            .unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].content, SYSTEM_PROMPT);
        assert_eq!(messages[1].content, latest);
        assert_eq!(cv.messages.len(), 3);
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
