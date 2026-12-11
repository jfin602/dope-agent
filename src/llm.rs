use serde::Deserialize;
use std::sync::{Mutex, OnceLock};
use std::{error::Error, io, time::Duration};

use crate::config::AgentConfig;
use crate::context::agent_context::AgentContext;

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
}

pub fn ask(config: &AgentConfig, prompt: &str) -> Result<String, Box<dyn Error + Send + Sync>> {
    // Get access to our shared conversation
    let mut history = conversation()
        .lock()
        .map_err(|_| io::Error::other("AgentContext lock poisoned"))?;

    // Prepare previous messages plus the new prompt
    let messages = history.build_prompt(prompt, &config.budget)?;

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;

    let response: Completion = client
        .post(&config.endpoint)
        .json(&serde_json::json!({
            "model": &config.model,
            "messages": messages,
            "max_tokens": config.budget.reserved_output,
            "stream": false
        }))
        .send()?
        .error_for_status()?
        .json()?;

    let answer = response
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Model returned no assistant text.",
            )
        })?;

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
