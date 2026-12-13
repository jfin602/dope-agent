use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    Ping,
    Uptime,
    Ask {
        prompt: String,
    },
    AskWithFile {
        prompt: String,
        path: String,
    },
    AskWithSelection {
        prompt: String,
        read_path: Option<String>,
        write_path: Option<String>,
    },
    AskStream {
        turn_id: u64,
        prompt: String,
        read_path: Option<String>,
        write_path: Option<String>,
    },
    CancelTurn {
        turn_id: u64,
    },
    TurnStatus {
        turn_id: u64,
    },
    MemoryList {
        before_id: Option<i64>,
    },
    MemoryDelete {
        id: i64,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: i64,
    pub created_at: String,
    pub user_preview: String,
    pub answer_preview: String,
    pub tool_backed: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Pong,
    Uptime {
        seconds: u64,
        formatted: String,
    },
    Message {
        text: String,
    },
    Stream {
        turn_id: u64,
        event_id: u64,
        event: StreamEvent,
    },
    TurnStatus {
        turn_id: u64,
        state: TurnState,
    },
    Approval {
        id: String,
        summary: String,
    },
    MemoryPage {
        entries: Vec<MemoryEntry>,
        next_before_id: Option<i64>,
    },
    MemoryDeleted {
        id: i64,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    Active,
    CancelRequested,
    Settled,
    Unknown,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StreamEvent {
    Delta { text: String },
    FinalChunk { text: String },
    Complete,
    Error { message: String },
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub id: String,
    pub approve: bool,
}

#[cfg(test)]
mod tests {
    use super::{MemoryEntry, Request, Response, StreamEvent, TurnState};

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
            Request::AskWithSelection {
                prompt: "Summarize and save".into(),
                read_path: Some("/tmp/source.txt".into()),
                write_path: Some("/tmp/summary.md".into()),
            },
            Request::AskStream {
                turn_id: 9,
                prompt: "Say hello".into(),
                read_path: None,
                write_path: None,
            },
            Request::CancelTurn { turn_id: 9 },
            Request::TurnStatus { turn_id: 9 },
            Request::MemoryList {
                before_id: Some(21),
            },
            Request::MemoryDelete { id: 21 },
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
            Response::Stream {
                turn_id: 9,
                event_id: 1,
                event: StreamEvent::Delta { text: "Hi".into() },
            },
            Response::TurnStatus {
                turn_id: 9,
                state: TurnState::CancelRequested,
            },
            Response::Approval {
                id: "one-use".into(),
                summary: "Open website: https://example.com".into(),
            },
            Response::MemoryPage {
                entries: vec![MemoryEntry {
                    id: 21,
                    created_at: "2026-12-12T00:00:00Z".into(),
                    user_preview: "hello".into(),
                    answer_preview: "world".into(),
                    tool_backed: false,
                }],
                next_before_id: None,
            },
            Response::MemoryDeleted { id: 21 },
            Response::Error {
                message: "bad request".into(),
            },
        ] {
            let json = serde_json::to_vec(&response).unwrap();
            assert_eq!(serde_json::from_slice::<Response>(&json).unwrap(), response);
        }
    }
}
