use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use std::{error::Error, io, time::Duration};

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

pub fn ask(model: &str, prompt: &str) -> Result<String, Box<dyn Error + Send + Sync>> {
    // Get access to our shared conversation
    let mut history = conversation()
        .lock()
        .map_err(|_| io::Error::other("Conversation lock poisoned"))?;

    // Prepare previous messages plus the new prompt
    let messages = history.with_user(prompt);

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;

    let response: Completion = client
        .post("http://127.0.0.1:1234/v1/chat/completions")
        .json(&serde_json::json!({
            "model": model,
            "messages": messages,
            "max_tokens": 512,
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
    history.remember(prompt, &answer);

    Ok(answer)
}

#[derive(Clone, Serialize)]
struct ChatMessage {
    role: String,
    content: String,
}

struct Conversation {
    messages: Vec<ChatMessage>,
}

impl Conversation {
    fn new() -> Self {
        Self {
            messages: vec![ChatMessage {
                role: "system".into(),
                content: "You are Dope Agent, a helpful Linux AI assistant.".into(),
            }],
        }
    }

    // Build the complete conversation including the latest prompt
    fn with_user(&self, prompt: &str) -> Vec<ChatMessage> {
        let mut messages = self.messages.clone();

        messages.push(ChatMessage {
            role: "user".into(),
            content: prompt.into(),
        });

        messages
    }

    // Save the user prompt and assistant response
    fn remember(&mut self, prompt: &str, answer: &str) {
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

// Shared conversation state across daemon worker threads
static CONVERSATION: OnceLock<Mutex<Conversation>> = OnceLock::new();

fn conversation() -> &'static Mutex<Conversation> {
    CONVERSATION.get_or_init(|| Mutex::new(Conversation::new()))
}
