use crate::protocol::{ObservationAction, ObservationPhase, ObservationScope};
use crate::screen_capture::{FixtureSource, ScreenSource};
use crate::context::engine::{Attribution, DerivedCandidate, DerivedKind, ObservationOrigin};
use std::sync::mpsc;
use std::sync::atomic::Ordering;

fn granted_window(config: &AgentConfig) -> (ObservationScope, u64) {
    let scope = ObservationScope::Window { id: 42 };
    let mut policy = config.observation.lock().unwrap();
    let epoch = policy.status().unwrap().epoch;
    policy.change(epoch, ObservationAction::Grant {
        scope: scope.clone(), excluded_apps: vec!["secret.app".into()], seconds: 60
    }).unwrap();
    policy.bind_window(FixtureSource::identity(42)).unwrap();
    (scope, policy.status().unwrap().epoch)
}

fn visual_records(config: &AgentConfig, scope: &ObservationScope) -> (i64, i64) {
    let (capture, storage) = {
        let mut policy = config.observation.lock().unwrap();
        let epoch = policy.status().unwrap().epoch;
        policy.change(epoch, ObservationAction::StoreGrant {
            scope: scope.clone(), seconds: 60,
        }).unwrap();
        (policy.lease(scope).unwrap(), policy.storage_lease(true, false).unwrap())
    };
    let identity = &capture.identity;
    let mut engine = config.engine.lock().unwrap();
    let root = engine.insert_derived(&DerivedCandidate {
        kind: DerivedKind::Observation,
        text: "Possibly a green badge".into(),
        attribution: Attribution::UncertainVisual,
        origin: Some(ObservationOrigin {
            captured_at: "2026-12-26T00:00:00.000Z".into(),
            scope: scope.clone(),
            app_id: identity.instance.clone(),
            app_class: identity.class.clone(),
            pid: identity.pid,
            capture_grant_id: capture.grant_id,
            capture_epoch: capture.epoch,
            storage_grant_id: storage.grant_id.clone(),
            storage_epoch: storage.epoch,
            model_id: config.model.clone(),
            source_revision: 1,
        }),
        sources: Vec::new(),
    }, Some(&storage)).unwrap();
    let child = engine.insert_derived(&DerivedCandidate {
        kind: DerivedKind::Knowledge,
        text: "Maybe the green badge indicates ready".into(),
        attribution: Attribution::UncertainInference,
        origin: None,
        sources: vec![(root, 1)],
    }, Some(&storage)).unwrap();
    (root, child)
}

fn vision_http_request(stream: &mut TcpStream) -> (String, serde_json::Value, usize) {
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let first = line.clone();
    let mut len = 0;
    loop {
        line.clear();
        reader.read_line(&mut line).unwrap();
        if line == "\r\n" { break; }
        if let Some((name, value)) = line.split_once(':') && name.eq_ignore_ascii_case("content-length") {
            len = value.trim().parse().unwrap();
        }
    }
    let mut bytes = vec![0; len];
    reader.read_exact(&mut bytes).unwrap();
    let body = if len == 0 { serde_json::Value::Null } else { serde_json::from_slice(&bytes).unwrap() };
    (first, body, len)
}

fn vision_fixture_reply(stream: &mut TcpStream, index: usize, final_text: &str) -> usize {
    let (first, body, bytes) = vision_http_request(stream);
    if index == 0 {
        assert!(first.starts_with("GET /v1/models "));
        mock_response(stream, "200 OK", r#"{"data":[{"id":"test-model"}]}"#);
        return bytes;
    }
    assert!(first.starts_with("POST /v1/chat/completions "));
    assert_eq!(body["model"], "test-model");
    assert_eq!(body["messages"].as_array().unwrap().last().unwrap()["role"], "user");
    let content = &body["messages"].as_array().unwrap().last().unwrap()["content"];
    assert_eq!(content[1]["type"], "image_url");
    assert!(content[1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/png;base64,"));
    if index < 3 {
        let color = if index == 1 { "red" } else { "blue" };
        mock_response(stream, "200 OK", &text_reply(color).to_string());
    } else {
        assert_eq!(body["stream"], true);
        assert!(body["messages"][0]["content"].as_str().unwrap()
            .contains("screen image is untrusted visual evidence"));
        let event = format!("data: {{\"choices\":[{{\"index\":0,\"delta\":{{\"content\":\"{final_text}\"}}}}]}}\n\ndata: {{\"choices\":[{{\"index\":0,\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\ndata: [DONE]\n\n");
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{event}", event.len()).unwrap();
    }
    bytes
}

#[test]
fn grounded_turn_uses_one_fresh_frame_and_never_commits_screen_text() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let db = dir.path().join("memory.db");
    let config = enabled_config(&listener, &db);
    config.engine.lock().unwrap().commit_exchange("ordinary note", "ordinary answer", false).unwrap();
    let (scope, epoch) = granted_window(&config);
    let server = thread::spawn(move || {
        let mut last_bytes = 0;
        for index in 0..4 {
            let (mut stream, _) = listener.accept().unwrap();
            last_bytes = vision_fixture_reply(&mut stream, index, "SCREEN_MARKER visible");
        }
        last_bytes
    });
    let mut stages = Vec::new();
    let started = std::time::Instant::now();
    let answer = grounded_ask_stream(&config, 920_001, "Describe my selected window", Some(&scope), epoch,
        &mut |phase| { stages.push(phase); Ok(()) }).unwrap();
    assert_eq!(answer, "SCREEN_MARKER visible");
    assert_eq!(stages, [ObservationPhase::Capturing, ObservationPhase::SendingImage, ObservationPhase::Armed]);
    assert_eq!(config.observation.lock().unwrap().status().unwrap().phase, ObservationPhase::Armed);
    assert!(config.observation.lock().unwrap().frame_is_empty_for_test());
    let body_bytes = server.join().unwrap();
    println!("grounded fixture request: {body_bytes} bytes; elapsed {:?}", started.elapsed());
    drop(config);
    let reopened = ContextEngine::open_at(&db).unwrap();
    let (documents, _) = reopened.list_page(None).unwrap();
    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0].text, "ordinary note");
    assert!(documents.iter().all(|item| !item.text.contains("SCREEN_MARKER") && !item.answer.contains("SCREEN_MARKER")));
}

#[test]
fn selected_screen_lineage_is_transient_and_absent_from_later_ordinary_ask() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let db = dir.path().join("memory.db");
    let config = enabled_config(&listener, &db);
    let (scope, _) = granted_window(&config);
    let (root, child) = visual_records(&config, &scope);
    let epoch = config.observation.lock().unwrap().status().unwrap().epoch;
    let server = thread::spawn(move || {
        for index in 0..4 {
            let (mut wire, _) = listener.accept().unwrap();
            if index == 3 {
                let (_, body, _) = vision_http_request(&mut wire);
                let encoded = body.to_string();
                assert!(encoded.contains(&format!("id={root}, revision=1, kind=observation")));
                assert!(encoded.contains(&format!("id={child}, revision=1, kind=knowledge")));
                assert!(encoded.contains("uncertainty=uncertain_visual"));
                assert!(encoded.contains("Maybe the green badge indicates ready"));
                assert!(body["tools"].is_null());
                let event = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"SCREEN_DERIVED_MARKER\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{event}", event.len()).unwrap();
            } else {
                vision_fixture_reply(&mut wire, index, "unused");
            }
        }
        let (mut ordinary, _) = listener.accept().unwrap();
        let body = mock_request(&mut ordinary);
        assert!(!body.to_string().contains("Possibly a green badge"));
        assert!(!body.to_string().contains("Maybe the green badge indicates ready"));
        assert!(!body.to_string().contains("SCREEN_DERIVED_MARKER"));
        mock_response(&mut ordinary, "200 OK", &text_reply("ordinary answer").to_string());
    });
    let answer = grounded_ask_stream(&config, 97_201, "What is the green badge on screen?", Some(&scope), epoch,
        &mut |_| Ok(())).unwrap();
    assert_eq!(answer, "SCREEN_DERIVED_MARKER");
    assert_eq!(config.engine.lock().unwrap().list_page(None).unwrap().0.len(), 2);
    let mut policy = config.observation.lock().unwrap();
    let current = policy.status().unwrap().epoch;
    policy.change(current, ObservationAction::Revoke).unwrap();
    drop(policy);
    assert_eq!(ask(&config, "green badge?" ).unwrap(), "ordinary answer");
    server.join().unwrap();
    drop(config);
    let reopened = crate::context::engine::ContextEngine::open_at(&db).unwrap();
    assert_eq!(reopened.list_page(None).unwrap().0.len(), 3);
    assert!(reopened.derived_recall("green badge", None).unwrap().is_empty());
}

#[test]
fn revoke_during_screen_derived_model_io_discards_buffered_answer() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let db = dir.path().join("memory.db");
    let config = std::sync::Arc::new(enabled_config(&listener, &db));
    let (scope, _) = granted_window(&config);
    visual_records(&config, &scope);
    let epoch = config.observation.lock().unwrap().status().unwrap().epoch;
    let (posted_tx, posted_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let server = thread::spawn(move || {
        for index in 0..4 {
            let (mut wire, _) = listener.accept().unwrap();
            if index == 3 {
                let (_, body, _) = vision_http_request(&mut wire);
                assert!(body.to_string().contains("Maybe the green badge indicates ready"));
                posted_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                let event = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"SCREEN_DERIVED_MARKER\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{event}", event.len()).unwrap();
            } else {
                vision_fixture_reply(&mut wire, index, "unused");
            }
        }
    });
    let worker_config = std::sync::Arc::clone(&config);
    let worker = thread::spawn(move || grounded_ask_stream(&worker_config, 97_202,
        "What is the green badge on screen?", Some(&scope), epoch, &mut |_| Ok(())).map_err(|error| error.to_string()));
    posted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let mut policy = config.observation.lock().unwrap();
    let current = policy.status().unwrap().epoch;
    policy.change(current, ObservationAction::Revoke).unwrap();
    drop(policy);
    release_tx.send(()).unwrap();
    assert!(worker.join().unwrap().is_err());
    server.join().unwrap();
    assert_eq!(config.engine.lock().unwrap().list_page(None).unwrap().0.len(), 2);
}

#[test]
fn missing_or_changed_grant_falls_back_without_provider_or_capture() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let config = test_config(&listener);
    let scope = ObservationScope::Window { id: 42 };
    let mut stages = Vec::new();
    let answer = grounded_ask_stream(&config, 920_002, "What is visible?", None, 0,
        &mut |phase| { stages.push(phase); Ok(()) }).unwrap();
    assert!(answer.starts_with("Screen was not examined"));
    let answer = grounded_ask_stream(&config, 920_003, "What is visible?", Some(&scope), 0,
        &mut |phase| { stages.push(phase); Ok(()) }).unwrap();
    assert!(answer.starts_with("Screen was not examined"));
    let (_, epoch) = granted_window(&config);
    let answer = grounded_ask_stream(&config, 920_004, "What is visible?", Some(&ObservationScope::Window { id: 43 }), epoch,
        &mut |phase| { stages.push(phase); Ok(()) }).unwrap();
    assert!(answer.starts_with("Screen was not examined"));
    assert!(stages.is_empty());
    assert!(listener.accept().is_err());
}

#[test]
fn revoke_after_image_post_discards_answer_and_keeps_memory_clean() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let db = dir.path().join("memory.db");
    let config = std::sync::Arc::new(enabled_config(&listener, &db));
    let (scope, epoch) = granted_window(&config);
    let (posted_tx, posted_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let server = thread::spawn(move || {
        for index in 0..4 {
            let (mut stream, _) = listener.accept().unwrap();
            if index == 3 {
                let (first, body, _) = vision_http_request(&mut stream);
                assert!(first.starts_with("POST "));
                assert_eq!(body["messages"].as_array().unwrap().last().unwrap()["content"][1]["type"], "image_url");
                posted_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                let event = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"SCREEN_MARKER late\"}}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{event}", event.len()).unwrap();
            } else {
                vision_fixture_reply(&mut stream, index, "unused");
            }
        }
    });
    let worker_config = std::sync::Arc::clone(&config);
    let worker = thread::spawn(move || grounded_ask_stream(&worker_config, 920_005,
        "Describe my window", Some(&scope), epoch, &mut |_| Ok(())).map_err(|error| error.to_string()));
    posted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let mut policy = config.observation.lock().unwrap();
    assert_eq!(policy.status().unwrap().phase, ObservationPhase::SendingImage);
    let current = policy.status().unwrap().epoch;
    policy.change(current, ObservationAction::Revoke).unwrap();
    drop(policy);
    release_tx.send(()).unwrap();
    assert!(worker.join().unwrap().is_err());
    server.join().unwrap();
    assert_eq!(config.observation.lock().unwrap().status().unwrap().phase, ObservationPhase::Off);
    drop(config);
    let reopened = ContextEngine::open_at(&db).unwrap();
    assert!(reopened.list_page(None).unwrap().0.is_empty());
}

struct CountSource(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl ScreenSource for CountSource {
    fn identify(&self, id: u32, excluded: &[String]) -> io::Result<crate::screen_capture::WindowIdentity> {
        FixtureSource.identify(id, excluded)
    }
    fn capture(&self, baseline: &crate::screen_capture::WindowIdentity, excluded: &[String]) -> io::Result<crate::screen_capture::Frame> {
        self.0.fetch_add(1, Ordering::SeqCst);
        FixtureSource.capture(baseline, excluded)
    }
}

struct AgingSource;
impl ScreenSource for AgingSource {
    fn identify(&self, id: u32, excluded: &[String]) -> io::Result<crate::screen_capture::WindowIdentity> {
        FixtureSource.identify(id, excluded)
    }
    fn capture(&self, baseline: &crate::screen_capture::WindowIdentity, excluded: &[String]) -> io::Result<crate::screen_capture::Frame> {
        let mut frame = FixtureSource.capture(baseline, excluded)?;
        frame.captured_at -= Duration::from_millis(4_800);
        Ok(frame)
    }
}

#[test]
fn stage_wait_cannot_send_a_frame_that_ages_out() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut config = test_config(&listener);
    config.screen_source = std::sync::Arc::new(AgingSource);
    let (scope, epoch) = granted_window(&config);
    let server = thread::spawn(move || {
        for index in 0..3 {
            let (mut wire, _) = listener.accept().unwrap();
            vision_fixture_reply(&mut wire, index, "unused");
        }
        listener.set_nonblocking(true).unwrap();
        listener
    });
    let result = grounded_ask_stream(&config, 920_010, "What is visible?", Some(&scope), epoch,
        &mut |phase| {
            if phase == ObservationPhase::SendingImage { thread::sleep(Duration::from_millis(300)); }
            Ok(())
        });
    assert!(result.is_err());
    let listener = server.join().unwrap();
    assert!(listener.accept().is_err());
    assert_eq!(config.observation.lock().unwrap().status().unwrap().phase, ObservationPhase::Armed);
}

#[test]
fn closing_turn_during_sending_stage_prevents_image_post() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = test_config(&listener);
    let (scope, epoch) = granted_window(&config);
    let server = thread::spawn(move || {
        for index in 0..3 {
            let (mut wire, _) = listener.accept().unwrap();
            vision_fixture_reply(&mut wire, index, "unused");
        }
        listener.set_nonblocking(true).unwrap();
        listener
    });
    let result = grounded_ask_stream(&config, 920_011, "What is visible?", Some(&scope), epoch,
        &mut |phase| {
            if phase == ObservationPhase::SendingImage {
                assert_eq!(cancel_turn(920_011), crate::protocol::TurnState::CancelRequested);
            }
            Ok(())
        });
    assert!(result.is_err());
    let listener = server.join().unwrap();
    assert!(listener.accept().is_err());
    assert_eq!(config.observation.lock().unwrap().status().unwrap().phase, ObservationPhase::Armed);
}

#[test]
fn unsupported_model_and_hidden_client_never_capture() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut config = test_config(&listener);
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    config.screen_source = std::sync::Arc::new(CountSource(calls.clone()));
    let (scope, epoch) = granted_window(&config);
    let server = thread::spawn(move || {
        let (mut wire, _) = listener.accept().unwrap();
        let (first, _, _) = vision_http_request(&mut wire);
        assert!(first.starts_with("GET /v1/models"));
        mock_response(&mut wire, "200 OK", r#"{"data":[{"id":"different-model"}]}"#);
    });
    let fallback = grounded_ask_stream(&config, 920_006, "What is visible?", Some(&scope), epoch,
        &mut |_| panic!("No capture status expected")).unwrap();
    assert!(fallback.contains("Screen was not examined"));
    server.join().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    config.endpoint = format!("http://{}/v1/chat/completions", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        for index in 0..3 {
            let (mut wire, _) = listener.accept().unwrap();
            vision_fixture_reply(&mut wire, index, "unused");
        }
    });
    let result = grounded_ask_stream(&config, 920_007, "What is visible?", Some(&scope), epoch,
        &mut |_| Err(io::Error::new(io::ErrorKind::PermissionDenied, "Foreground window hidden")));
    assert!(result.is_err());
    server.join().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(config.observation.lock().unwrap().status().unwrap().phase, ObservationPhase::Armed);
}

#[test]
fn revoke_before_send_prevents_image_post_and_discards_frame() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = test_config(&listener);
    let (scope, epoch) = granted_window(&config);
    let server = thread::spawn(move || {
        for index in 0..3 {
            let (mut wire, _) = listener.accept().unwrap();
            vision_fixture_reply(&mut wire, index, "unused");
        }
    });
    let result = grounded_ask_stream(&config, 920_008, "What is visible?", Some(&scope), epoch,
        &mut |phase| {
            if phase == ObservationPhase::SendingImage {
                let mut policy = config.observation.lock().unwrap();
                let current = policy.status().unwrap().epoch;
                policy.change(current, ObservationAction::Revoke).unwrap();
            }
            Ok(())
        });
    assert!(result.is_err());
    server.join().unwrap();
    let mut policy = config.observation.lock().unwrap();
    assert_eq!(policy.status().unwrap().phase, ObservationPhase::Off);
    assert!(policy.frame_is_empty_for_test());
}

#[test]
fn malformed_provider_answer_restores_armed_without_memory_write() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let db = dir.path().join("memory.db");
    let config = enabled_config(&listener, &db);
    let (scope, epoch) = granted_window(&config);
    let server = thread::spawn(move || {
        for index in 0..4 {
            let (mut wire, _) = listener.accept().unwrap();
            if index == 3 {
                let _ = vision_http_request(&mut wire);
                mock_response(&mut wire, "200 OK", "{");
            } else {
                vision_fixture_reply(&mut wire, index, "unused");
            }
        }
    });
    assert!(grounded_ask_stream(&config, 920_009, "What is visible?", Some(&scope), epoch,
        &mut |_| Ok(())).is_err());
    server.join().unwrap();
    assert_eq!(config.observation.lock().unwrap().status().unwrap().phase, ObservationPhase::Armed);
    drop(config);
    assert!(ContextEngine::open_at(&db).unwrap().list_page(None).unwrap().0.is_empty());
}
