use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    Ping,
    Uptime,
    Ask { prompt: String },
    AskWithFile { prompt: String, path: String },
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Pong,
    Uptime { seconds: u64, formatted: String },
    Message { text: String },
    Error { message: String },
}

#[cfg(test)]
mod tests {
    use super::{Request, Response};

    #[test]
    fn requests_round_trip() {
        for request in [
            Request::Ping,
            Request::Uptime,
            Request::Ask {
                prompt: "Hello".into(),
            },
            Request::AskWithFile {
                prompt: "Explain this file".into(),
                path: "/tmp/example.txt".into(),
            },
        ] {
            let json = serde_json::to_vec(&request).unwrap();
            assert_eq!(serde_json::from_slice::<Request>(&json).unwrap(), request);
        }
    }

    #[test]
    fn responses_round_trip() {
        for response in [
            Response::Pong,
            Response::Uptime {
                seconds: 42,
                formatted: "42 seconds".into(),
            },
            Response::Message {
                text: "hello 🌿".into(),
            },
            Response::Error {
                message: "bad request".into(),
            },
        ] {
            let json = serde_json::to_vec(&response).unwrap();
            assert_eq!(serde_json::from_slice::<Response>(&json).unwrap(), response);
        }
    }
}
