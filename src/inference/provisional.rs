//! A bounded, evidence-free Mentor thought for the currently admitted turn.
//! This request never joins the agent transcript or the normal reasoning lane.

use std::io;
use std::time::{Duration, Instant};

use serde_json::json;

use super::provider::{self, ProviderReply, TransportState};
use crate::config::AgentConfig;
use crate::context::agent_context::MENTOR_POLICY;

pub(crate) const DEADLINE: Duration = Duration::from_secs(10);
// Live answer-latency and memory gates are still open. Keep the branch opt-in
// internally until those gates pass on the exact loaded model.
pub(crate) const ENABLED: bool = false;

const INSTRUCTION: &str = "Give one short, personalized, open-ended question that helps the learner approach their current request. Use only the request below and this trusted Mentor policy. Do not claim to have seen code, files, documentation, compiler output, tests, or completed work. Do not promise what a later answer will contain. Ask one question only, without a preface, answer, tool call, or factual claim.";

pub(crate) fn generate(config: &AgentConfig, prompt: &str, started: Instant) -> io::Result<String> {
    generate_for(&config.endpoint, &config.model, prompt, started)
}

fn generate_for(endpoint: &str, model: &str, prompt: &str, started: Instant) -> io::Result<String> {
    if started.elapsed() >= DEADLINE {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Provisional deadline expired",
        ));
    }
    if prompt.is_empty()
        || prompt.len() > 4_096
        || !provider::has_parallel_capacity(endpoint, model)
    {
        return Err(io::Error::other(
            "Provisional capacity or input unavailable",
        ));
    }
    let timeout = DEADLINE.saturating_sub(started.elapsed());
    if timeout.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Provisional deadline expired",
        ));
    }
    let body = json!({
        "model": model,
        "messages": [
            {"role": "system", "content": format!("{MENTOR_POLICY} {INSTRUCTION}")},
            {"role": "user", "content": prompt}
        ],
        "max_tokens": 80,
        "stream": false
    });
    let mut transport = TransportState::NotSent;
    let reply = provider::complete(endpoint, &body, 0, timeout, &mut transport)
        .map_err(io::Error::other)?;
    if started.elapsed() >= DEADLINE {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Provisional deadline expired",
        ));
    }
    let ProviderReply::Text(text) = reply else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Provisional returned a tool",
        ));
    };
    validate(&text)
}

fn validate(text: &str) -> io::Result<String> {
    let text = text.trim();
    let starts_open = [
        "what ", "how ", "which ", "why ", "where ", "when ", "could ", "would ",
    ]
    .iter()
    .any(|start| text.to_ascii_lowercase().starts_with(start));
    if text.is_empty()
        || text.len() > 300
        || text.chars().any(char::is_control)
        || !starts_open
        || !text.ends_with('?')
        || text.matches('?').count() != 1
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Provisional did not meet the question contract",
        ));
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn rejects_answers_and_unbounded_or_multiple_questions() {
        assert!(validate("Try checking the borrow.").is_err());
        assert!(validate("What failed? Why?").is_err());
        assert!(validate(&format!("What {}?", "x".repeat(300))).is_err());
        assert_eq!(
            validate("What part of the error feels most surprising?").unwrap(),
            "What part of the error feels most surprising?"
        );
    }

    #[test]
    fn deadline_aborts_one_request_without_a_retry() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!(
            "http://{}/v1/chat/completions",
            listener.local_addr().unwrap()
        );
        let server = thread::spawn(move || {
            for call in 0..2 {
                let (mut wire, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(wire.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert_eq!(line.starts_with("GET "), call == 0);
                let mut length = 0;
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some((key, value)) = line.split_once(':')
                        && key.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                }
                if call == 0 {
                    let body = serde_json::json!({"models":[{"key":"exact","loaded_instances":[
                        {"id":"exact","config":{"parallel":2}}
                    ]}]})
                    .to_string();
                    write!(
                        wire,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap();
                } else {
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(body["max_tokens"], 80);
                    assert!(body.get("tools").is_none());
                    assert_eq!(body["messages"].as_array().unwrap().len(), 2);
                    thread::sleep(Duration::from_millis(800));
                }
            }
        });
        let started = Instant::now() - DEADLINE + Duration::from_millis(500);
        let result = generate_for(
            &endpoint,
            "exact",
            "How can I reason about ownership?",
            started,
        );
        assert!(result.is_err());
        assert!(started.elapsed() < DEADLINE + Duration::from_millis(200));
        server.join().unwrap();
    }

    #[test]
    fn one_loaded_slot_fails_closed_before_a_provisional_post() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!(
            "http://{}/v1/chat/completions",
            listener.local_addr().unwrap()
        );
        listener.set_nonblocking(true).unwrap();
        let server = thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(2);
            let mut wire = loop {
                match listener.accept() {
                    Ok((wire, _)) => break wire,
                    Err(error)
                        if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < until =>
                    {
                        thread::sleep(Duration::from_millis(2))
                    }
                    Err(error) => panic!("Capacity request missing: {error}"),
                }
            };
            let mut reader = BufReader::new(wire.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("GET "));
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
            }
            let body = serde_json::json!({"models":[{"key":"exact","loaded_instances":[
                {"id":"exact","config":{"parallel":1}}
            ]}]})
            .to_string();
            write!(
                wire,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            thread::sleep(Duration::from_millis(100));
            assert!(
                listener.accept().is_err(),
                "A provisional POST bypassed capacity"
            );
        });
        assert!(generate_for(&endpoint, "exact", "How can I start?", Instant::now()).is_err());
        server.join().unwrap();
    }
}
