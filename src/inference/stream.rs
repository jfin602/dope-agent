//! Bounded OpenAI-style SSE assembly. Only final, complete tool batches leave this module.

use std::io::{self, BufRead, Read};
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use super::provider::ToolCall;

const MAX_WIRE: usize = 262_144;
const MAX_LINE: usize = 8_192;
const MAX_EVENT: usize = 16_384;
const MAX_TEXT: usize = 32_768;
const MAX_CALLS: usize = 8;
const MAX_ARGS: usize = 8_192;

pub(super) struct StreamOutput {
    pub(super) content: Option<String>,
    pub(super) tool_calls: Vec<ToolCall>,
}

#[derive(Default)]
struct PartialCall {
    id: String,
    kind: String,
    name: String,
    arguments: String,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn append_field(target: &mut String, value: Option<&str>, limit: usize) -> io::Result<()> {
    if let Some(value) = value {
        if target.len() + value.len() > limit {
            return Err(invalid("Streaming field exceeds its limit"));
        }
        target.push_str(value);
    }
    Ok(())
}

fn set_metadata(target: &mut String, value: Option<&str>, limit: usize) -> io::Result<()> {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        if value.len() > limit {
            return Err(invalid("Streaming tool metadata exceeds its limit"));
        }
        if target.is_empty() {
            target.push_str(value);
        } else if target != value {
            return Err(invalid("Conflicting streamed tool metadata"));
        }
    }
    Ok(())
}

pub(super) fn decode<R: BufRead>(
    reader: &mut R,
    answer_only: bool,
    cancelled: Option<&AtomicBool>,
    settled: &mut bool,
    on_answer: &mut dyn FnMut(&str) -> io::Result<()>,
) -> io::Result<StreamOutput> {
    let mut wire_bytes = 0;
    let mut line = Vec::new();
    let mut event = Vec::new();
    let mut text = String::new();
    let mut calls: Vec<PartialCall> = Vec::new();
    let mut finish = None::<String>;
    let mut done = false;
    loop {
        if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire)) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Model stream cancelled",
            ));
        }
        line.clear();
        let read = reader
            .take((MAX_LINE + 1) as u64)
            .read_until(b'\n', &mut line)?;
        if read == 0 {
            break;
        }
        if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire)) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Model stream cancelled",
            ));
        }
        wire_bytes += read;
        if wire_bytes > MAX_WIRE || read > MAX_LINE || !line.ends_with(b"\n") {
            return Err(invalid("Model stream is incomplete or oversized"));
        }
        let trimmed = line.strip_suffix(b"\n").unwrap().strip_suffix(b"\r");
        let trimmed = trimmed.unwrap_or_else(|| line.strip_suffix(b"\n").unwrap());
        if trimmed.is_empty() {
            if event.is_empty() {
                continue;
            }
            if event == b"[DONE]" {
                event.clear();
                done = true;
                *settled = true;
                break;
            }
            let parsed: Value =
                serde_json::from_slice(&event).map_err(|_| invalid("Malformed model SSE event"))?;
            event.clear();
            if parsed.get("error").is_some() {
                return Err(invalid("Model stream reported an error"));
            }
            let choices = parsed
                .get("choices")
                .and_then(Value::as_array)
                .ok_or_else(|| invalid("Model SSE event has no choices"))?;
            if choices.is_empty() && parsed.get("usage").is_some() {
                continue;
            }
            if choices.len() != 1 || choices[0]["index"] != 0 {
                return Err(invalid("Model SSE choice index is invalid"));
            }
            if finish.is_some() {
                return Err(invalid("Model stream sent a choice after its terminal"));
            }
            let choice = &choices[0];
            if let Some(reason) = choice["finish_reason"].as_str()
                && finish.replace(reason.to_owned()).is_some()
            {
                return Err(invalid("Duplicate model stream terminal"));
            }
            let delta = &choice["delta"];
            if !delta.is_object() {
                return Err(invalid("Model SSE delta is invalid"));
            }
            if let Some(content) = delta["content"].as_str() {
                append_field(&mut text, Some(content), MAX_TEXT)?;
                if answer_only && !content.is_empty() {
                    on_answer(content)?;
                }
            } else if !delta["content"].is_null() {
                return Err(invalid("Model SSE content is invalid"));
            }
            if let Some(chunks) = delta["tool_calls"].as_array() {
                for chunk in chunks {
                    let index = chunk["index"]
                        .as_u64()
                        .ok_or_else(|| invalid("Tool chunk has no index"))?
                        as usize;
                    if index >= MAX_CALLS || index > calls.len() {
                        return Err(invalid("Tool chunk index is invalid"));
                    }
                    if index == calls.len() {
                        calls.push(PartialCall::default());
                    }
                    let call = &mut calls[index];
                    set_metadata(&mut call.id, chunk["id"].as_str(), 128)?;
                    set_metadata(&mut call.kind, chunk["type"].as_str(), 32)?;
                    set_metadata(&mut call.name, chunk["function"]["name"].as_str(), 32)?;
                    append_field(
                        &mut call.arguments,
                        chunk["function"]["arguments"].as_str(),
                        MAX_ARGS,
                    )?;
                }
            } else if !delta["tool_calls"].is_null() {
                return Err(invalid("Model SSE tool chunks are invalid"));
            }
            continue;
        }
        if trimmed.starts_with(b":") {
            continue;
        }
        let data = trimmed
            .strip_prefix(b"data:")
            .ok_or_else(|| invalid("Unsupported model SSE field"))?;
        let data = data.strip_prefix(b" ").unwrap_or(data);
        if !event.is_empty() {
            event.push(b'\n');
        }
        event.extend_from_slice(data);
        if event.len() > MAX_EVENT {
            return Err(invalid("Model SSE event exceeds limit"));
        }
    }
    if !done || !event.is_empty() {
        return Err(invalid("Model stream ended before [DONE]"));
    }
    if finish.as_deref() == Some("length") {
        return Err(super::provider::output_limit());
    }
    if !matches!(finish.as_deref(), Some("stop" | "tool_calls")) {
        return Err(invalid("Model stream did not finish successfully"));
    }
    if finish.as_deref() == Some("tool_calls") && calls.is_empty() {
        return Err(invalid("Model stream omitted tool calls"));
    }
    let mut tool_calls = Vec::with_capacity(calls.len());
    for call in calls {
        tool_calls.push(
            serde_json::from_value::<ToolCall>(serde_json::json!({
                "id": call.id,
                "type": call.kind,
                "function": {"name": call.name, "arguments": call.arguments}
            }))
            .map_err(|_| invalid("Malformed complete streamed tool call"))?,
        );
    }
    Ok(StreamOutput {
        content: (!text.is_empty()).then_some(text),
        tool_calls,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    fn parse(bytes: &[u8]) -> io::Result<(StreamOutput, String)> {
        let mut emitted = String::new();
        let result = decode(
            &mut BufReader::with_capacity(1, bytes),
            true,
            None,
            &mut false,
            &mut |text| {
                emitted.push_str(text);
                Ok(())
            },
        )?;
        Ok((result, emitted))
    }

    #[test]
    fn fragmented_utf8_and_reasoning_are_separate() {
        let bytes = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"reasoning_content\":\"private\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hi \"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"\xf0\x9f\x8c\xbf\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        let (result, emitted) = parse(bytes).unwrap();
        assert_eq!(result.content.as_deref(), Some("Hi 🌿"));
        assert_eq!(emitted, "Hi 🌿");
    }

    #[test]
    fn unclassified_stream_keeps_answer_for_final_only() {
        let bytes = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Final text.\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        let mut emitted = String::new();
        let result = decode(
            &mut BufReader::new(&bytes[..]),
            false,
            None,
            &mut false,
            &mut |delta| {
                emitted.push_str(delta);
                Ok(())
            },
        )
        .unwrap();
        assert!(emitted.is_empty());
        assert_eq!(result.content.as_deref(), Some("Final text."));
    }

    #[test]
    fn cancellation_rejects_complete_tail_after_first_delta() {
        let bytes = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"First.\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\" Second.\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        let cancelled = AtomicBool::new(false);
        let mut emitted = String::new();
        let error = decode(
            &mut BufReader::new(&bytes[..]),
            true,
            Some(&cancelled),
            &mut false,
            &mut |delta| {
                emitted.push_str(delta);
                cancelled.store(true, Ordering::Release);
                Ok(())
            },
        )
        .err()
        .unwrap();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert_eq!(emitted, "First.");
    }

    #[test]
    fn terminal_and_size_fail_closed() {
        let base = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"x\"},\"finish_reason\":\"stop\"}]}\n\n";
        assert!(parse(base).is_err());
        let length = b"data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n";
        assert!(
            parse(length)
                .err()
                .unwrap()
                .to_string()
                .contains("output token limit")
        );
        let mut long = b"data: ".to_vec();
        long.extend(vec![b'x'; MAX_LINE]);
        long.extend_from_slice(b"\n\n");
        assert!(parse(&long).is_err());
        let mut long_wire = Vec::new();
        let event = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"x\"}}]}\n\n";
        while long_wire.len() <= MAX_WIRE {
            long_wire.extend_from_slice(event);
        }
        assert!(parse(&long_wire).is_err());
        assert!(parse(b"data: {nope}\n\n").is_err());
    }

    #[test]
    fn tool_chunks_assemble_only_after_terminal() {
        let bytes = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"one\",\"type\":\"function\",\"function\":{\"name\":\"read\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"a.txt\\\"}\"}}]}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\ndata: [DONE]\n\n";
        let (result, emitted) = parse(bytes).unwrap();
        assert!(emitted.is_empty());
        assert_eq!(result.tool_calls.len(), 1);
        assert_eq!(result.tool_calls[0].name(), "read");
        assert_eq!(result.tool_calls[0].arguments(), "{\"path\":\"a.txt\"}");
    }

    #[test]
    fn repeated_tool_type_is_metadata_not_more_type_text() {
        let first = serde_json::json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"open","arguments":"{\"kind\":\"application\",\"id\":\""}}]}}]});
        let repeated = serde_json::json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"open","arguments":""}}]}}]});
        let last = serde_json::json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"open","arguments":"google-chrome.desktop\"}"}}]}}]});
        let finish =
            serde_json::json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]});
        let mut stream = format!("data: {first}\n\n");
        for _ in 0..15 {
            stream.push_str(&format!("data: {repeated}\n\n"));
        }
        stream.push_str(&format!(
            "data: {last}\n\ndata: {finish}\n\ndata: [DONE]\n\n"
        ));
        let (result, spoken) = parse(stream.as_bytes()).unwrap();
        assert!(spoken.is_empty());
        assert_eq!(result.tool_calls.len(), 1);
        assert_eq!(result.tool_calls[0].name(), "open");
        assert_eq!(
            result.tool_calls[0].arguments(),
            "{\"kind\":\"application\",\"id\":\"google-chrome.desktop\"}"
        );
    }

    #[test]
    fn changed_tool_metadata_is_rejected() {
        let first = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"one\",\"type\":\"function\",\"function\":{\"name\":\"open\",\"arguments\":\"{}\"}}]}}]}\n\n";
        let changed = b"data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"type\":\"other\"}]}}]}\n\n";
        let mut stream = first.to_vec();
        stream.extend_from_slice(changed);
        assert!(
            parse(&stream)
                .err()
                .unwrap()
                .to_string()
                .contains("Conflicting streamed tool metadata")
        );
    }
}
