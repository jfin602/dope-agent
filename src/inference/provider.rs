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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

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
        assert_eq!(result.as_deref(), Some("Hello from the mock provider!"));
        server.join().unwrap();
    }
}
