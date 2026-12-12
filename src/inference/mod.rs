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

// Shared conversation state across daemon worker threads
static CONVERSATION: OnceLock<Mutex<AgentContext>> = OnceLock::new();

fn conversation() -> &'static Mutex<AgentContext> {
    CONVERSATION.get_or_init(|| Mutex::new(AgentContext::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::context_budget::ContextBudget;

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
}
