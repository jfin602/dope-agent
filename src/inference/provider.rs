use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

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

pub(super) fn complete(endpoint: &str, body: &Value) -> Result<Option<String>, reqwest::Error> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;

    let response: Completion = client
        .post(endpoint)
        .json(body)
        .send()?
        .error_for_status()?
        .json()?;

    Ok(response
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content))
}
