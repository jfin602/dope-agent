use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{self, Read};
use std::time::Duration;

#[derive(Deserialize)]
pub(super) struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
pub(super) struct Choice {
    message: Message,
}

#[derive(Deserialize)]
pub(super) struct Message {
    content: Option<String>,

    #[serde(default)]
    tool_calls: Vec<ToolCall>,
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct ToolCall {
    id: String,

    #[serde(rename = "type")]
    kind: String,

    function: FunctionCall,
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct FunctionCall {
    name: String,
    arguments: String,
}

impl ToolCall {
    pub(super) fn has_valid_shape(&self) -> bool {
        self.kind == "function"
            && !self.id.trim().is_empty()
            && self.id.len() <= 128
            && !self.function.name.trim().is_empty()
            && self.function.name.len() <= 32
            && serde_json::from_str::<Value>(&self.function.arguments)
                .is_ok_and(|args| args.is_object())
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    pub(super) fn name(&self) -> &str {
        &self.function.name
    }

    pub(super) fn arguments(&self) -> &str {
        &self.function.arguments
    }
}

#[derive(Deserialize)]
pub(super) enum ProviderReply {
    Text(String),
    ToolCalls(Vec<ToolCall>),
}

pub(super) fn complete(
    endpoint: &str,
    body: &Value,
) -> Result<ProviderReply, Box<dyn std::error::Error + Send + Sync>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;

    let response = client.post(endpoint).json(body).send().map_err(|error| {
        let message = if error.is_connect() {
            "Cannot connect to the local model server"
        } else if error.is_timeout() {
            "Local model server timed out"
        } else {
            "Local model request failed"
        };
        io::Error::other(format!("{message}: {error}"))
    })?;
    if !response.status().is_success() {
        let status = response.status();
        let detail =
            if status == reqwest::StatusCode::BAD_REQUEST && body["tool_choice"] == "required" {
                "; required tool_choice may be unsupported by this LM Studio engine"
            } else {
                ""
            };
        return Err(
            io::Error::other(format!("Local model server returned HTTP {status}{detail}")).into(),
        );
    }
    let mut bytes = Vec::new();
    response.take(65_537).read_to_end(&mut bytes)?;
    if bytes.len() > 65_536 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Local model response exceeds 64 KiB",
        )
        .into());
    }
    let response: Completion = serde_json::from_slice(&bytes).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Malformed local model response: {error}"),
        )
    })?;

    let choice = response
        .choices
        .into_iter()
        .next()
        .ok_or("Model returned no choices")?;

    let message = choice.message;

    if !message.tool_calls.is_empty() {
        Ok(ProviderReply::ToolCalls(message.tool_calls))
    } else {
        match message.content {
            Some(text) if !text.trim().is_empty() => Ok(ProviderReply::Text(text)),

            _ => Err("Model returned no text or tool calls".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn parses_model_tool_call() {
        let json = r#"
    {
        "choices": [
            {
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [
                        {
                            "id": "call_001",
                            "type": "function",
                            "function": {
                                "name": "read",
                                "arguments": "{\"path\":\"README.md\"}"
                            }
                        }
                    ]
                },
                "finish_reason": "tool_calls"
            }
        ]
    }
    "#;

        // Convert the JSON into our Rust structs.
        let completion: Completion = serde_json::from_str(json).unwrap();

        // Get the first assistant response.
        let message = &completion.choices[0].message;

        // This response contains no ordinary text.
        assert_eq!(message.content, None);

        // The model requested exactly one tool.
        assert_eq!(message.tool_calls.len(), 1);

        // Inspect that tool request.
        let tool = &message.tool_calls[0];

        assert_eq!(tool.id, "call_001");
        assert_eq!(tool.kind, "function");
        assert_eq!(tool.function.name, "read");

        // Arguments are still a JSON-encoded String.
        assert_eq!(tool.function.arguments, r#"{"path":"README.md"}"#);
    }

    #[test]
    fn receieves_mock_provider_response() {
        // start a fake local http server
        // retrun a predefined json response
        // call complete() using the server's url
        // verify that the expected text is returned

        // Start a local tcp server
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();

        // Run our mock provider on another thread
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();

            // Receive the incoming HTTP request
            let mut buffer = [0_u8; 4096];
            let bytes_read = stream.read(&mut buffer).unwrap();

            assert!(bytes_read > 0);

            let body = r#"{
                    "choices": [
                        {
                            "message": {
                                "content": "Hello from the mock provider!"
                            }
                        }
                    ]
                }"#;

            let _: serde_json::Value = serde_json::from_str(body).unwrap();

            // Construct a valid HTTP response
            let response = format!(
                "HTTP/1.1 200 OK\r\n\
                Content-Type: application/json\r\n\
                Content-Length: {}\r\n\
                Connection: close\r\n\
                \r\n\
                {}",
                body.len(),
                body
            );

            stream.write_all(response.as_bytes()).unwrap();
        });

        // Point our real provider function at the fake server
        let endpoint = format!("http://{address}/v1/chat/completions");

        let request_body = serde_json::json!({
            "model": "test-model",
            "messages": {},
            "max_tokens": 128,
            "stream": false
        });

        let result = complete(&endpoint, &request_body).unwrap();

        // Verify the assistant response was extracted
        match result {
            ProviderReply::Text(text) => {
                assert_eq!(text, "Hello from the mock provider!");
            }

            ProviderReply::ToolCalls(_) => {
                panic!("Expected a text response, but received tool calls");
            }
        }
        server.join().unwrap();
    }
}
