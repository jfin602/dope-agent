mod recovery_tests {
    use super::*;
    use serde_json::{Value, json};
    use std::time::Instant;

    fn sse(wire: &mut TcpStream, delta: Value, reason: &str) {
        let event = json!({"choices":[{"index":0,"delta":delta}]});
        let finish = json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}]});
        let body = format!("data: {event}\n\ndata: {finish}\n\ndata: [DONE]\n\n");
        write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    }

    fn call(name: &str, arguments: Value) -> Value {
        json!({"tool_calls":[{"index":0,"id":"one","type":"function",
            "function":{"name":name,"arguments":arguments.to_string()}}]})
    }

    #[test]
    fn f3_one_retry_reuses_request_and_only_complete_pair_is_saved() {
        for streaming in [false, true] {
            for final_reason in ["stop", "length"] {
                let dir = private_tempdir();
                let path = dir.path().join("memory.db");
                let listener = TcpListener::bind("127.0.0.1:0").unwrap();
                let config = enabled_config(&listener, &path);
                let server = thread::spawn(move || {
                    let mut original = Value::Null;
                    for (i, reason) in ["length", final_reason].into_iter().enumerate() {
                        let (mut wire, _) = listener.accept().unwrap();
                        let mut request = mock_request(&mut wire);
                        assert_eq!(request["max_tokens"], if i == 0 { 512 } else { 1024 });
                        assert!(request.get("reasoning_effort").is_none());
                        request["max_tokens"] = 512.into();
                        if i == 0 {
                            original = request;
                        } else {
                            assert_eq!(original, request);
                        }
                        let text = if reason == "stop" {
                            "Completed."
                        } else {
                            "Discard incomplete."
                        };
                        if streaming {
                            sse(
                                &mut wire,
                                json!({"content":text,"reasoning_content":"hidden"}),
                                reason,
                            );
                        } else {
                            let body = json!({"choices":[{"message":{"content":text},"finish_reason":reason}]});
                            mock_response(&mut wire, "200 OK", &body.to_string());
                        }
                    }
                });
                let result = if streaming {
                    ask_selected_stream(
                        &config,
                        93_001,
                        "Compute a result",
                        None,
                        None,
                        &mut |_| panic!("No action"),
                        &mut |_| panic!("Final only"),
                    )
                } else {
                    ask(&config, "Compute a result")
                };
                server.join().unwrap();
                if final_reason == "stop" {
                    assert_eq!(result.unwrap(), "Completed.");
                    assert_eq!(stored_rows(&path).len(), 1);
                    assert_eq!(stored_rows(&path)[0].1, "Completed.");
                } else {
                    assert!(provider::is_output_limit(result.unwrap_err().as_ref()));
                    assert!(stored_rows(&path).is_empty());
                    let context = config
                        .conversation
                        .lock()
                        .unwrap()
                        .build_prompt("next", &config.budget)
                        .unwrap();
                    let fresh = AgentContext::new()
                        .build_prompt("next", &config.budget)
                        .unwrap();
                    assert_eq!(
                        serde_json::to_value(context).unwrap(),
                        serde_json::to_value(fresh).unwrap()
                    );
                }
                if streaming {
                    assert_eq!(turn_status(93_001), TurnState::Settled);
                }
            }
        }
    }

    #[test]
    fn f3_read_and_inspect_results_survive_retry_without_reexecution() {
        for name in ["read", "inspect"] {
            let dir = private_tempdir();
            let path = dir.path().join("selected.txt");
            std::fs::write(&path, "Selected evidence.").unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let mut config = test_config(&listener);
            config.stream_reasoning_effort = Some("none".into());
            let server = thread::spawn(move || {
                let mut continuation = Value::Null;
                for round in 0..3 {
                    let (mut wire, _) = listener.accept().unwrap();
                    let mut request = mock_request(&mut wire);
                    if round == 0 {
                        sse(
                            &mut wire,
                            call(
                                name,
                                if name == "read" {
                                    json!({"path":"selected.txt"})
                                } else {
                                    json!({"topic":"os"})
                                },
                            ),
                            "tool_calls",
                        );
                    } else {
                        let results: Vec<_> = request["messages"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .filter(|m| m["role"] == "tool")
                            .collect();
                        assert_eq!(results.len(), 1);
                        assert_eq!(results[0]["tool_call_id"], "one");
                        assert_eq!(request["max_tokens"], if round == 1 { 512 } else { 1024 });
                        request["max_tokens"] = 512.into();
                        if round == 1 {
                            continuation = request;
                        } else {
                            assert_eq!(continuation, request);
                        }
                        sse(
                            &mut wire,
                            json!({"content":if round == 1 {"Discard."} else {"Verified result."}}),
                            if round == 1 { "length" } else { "stop" },
                        );
                    }
                }
            });
            let answer = ask_selected_stream(
                &config,
                93_002,
                if name == "read" {
                    "Summarize selected text"
                } else {
                    "Inspect system status"
                },
                (name == "read").then_some(path.as_path()),
                None,
                &mut |_| panic!("No approval"),
                &mut |_| panic!("All tool rounds stay final-only"),
            );
            server.join().unwrap();
            assert_eq!(answer.unwrap(), "Verified result.");
        }
    }

    #[test]
    fn f3_approval_or_completed_write_blocks_retry_and_incomplete_memory() {
        for (name, approve) in [("open", false), ("write", false), ("write", true)] {
            let dir = private_tempdir();
            let destination = dir.path().join("note.txt");
            let memory = dir.path().join("memory.db");
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let config = enabled_config(&listener, &memory);
            let server = thread::spawn(move || {
                for round in 0..2 {
                    let (mut wire, _) = listener.accept().unwrap();
                    let _ = mock_request(&mut wire);
                    if round == 0 {
                        sse(
                            &mut wire,
                            call(
                                name,
                                if name == "open" {
                                    json!({"kind":"url","url":"https://example.com"})
                                } else {
                                    json!({"content":"once"})
                                },
                            ),
                            "tool_calls",
                        );
                    } else {
                        sse(&mut wire, json!({"content":"Unverified."}), "length");
                    }
                }
            });
            let mut approvals = 0;
            let answer = ask_selected_stream(
                &config,
                93_003,
                if name == "open" {
                    "Open https://example.com"
                } else {
                    "Save note"
                },
                None,
                (name == "write").then_some(destination.as_path()),
                &mut |_| {
                    approvals += 1;
                    Ok(approve)
                },
                &mut |_| panic!("Final only"),
            )
            .unwrap();
            server.join().unwrap();
            assert_eq!(approvals, 1);
            assert!(answer.contains("output token limit"), "{answer}");
            assert!(!answer.contains("Cannot connect"));
            assert!(stored_rows(&memory).is_empty());
            assert_eq!(destination.exists(), approve);
            if approve {
                assert_eq!(std::fs::read_to_string(destination).unwrap(), "once");
            }
        }
    }

    #[test]
    fn f3_provisional_output_or_cancelled_tail_never_retries() {
        for cancel in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let mut config = test_config(&listener);
            config.stream_reasoning_effort = Some("none".into());
            let server = thread::spawn(move || {
                let (mut wire, _) = listener.accept().unwrap();
                let request = mock_request(&mut wire);
                assert_eq!(request["reasoning_effort"], "none");
                sse(&mut wire, json!({"content":"Already emitted."}), "length");
            });
            let error = ask_selected_stream(
                &config,
                93_004,
                "Hello",
                None,
                None,
                &mut |_| panic!("No action"),
                &mut |_| {
                    if cancel {
                        cancel_turn(93_004);
                    }
                    Ok(())
                },
            )
            .unwrap_err();
            server.join().unwrap();
            if cancel {
                assert!(error.to_string().contains("cancel"));
            } else {
                assert!(provider::is_output_limit(error.as_ref()));
            }
            assert_eq!(turn_status(93_004), TurnState::Settled);
        }
    }

    #[test]
    fn f3_only_settled_length_is_retryable_not_late_events_or_transport() {
        let terminal =
            "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"length\"}]}\n\n";
        for tail in [
            "",
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"late\"}}]}\n\ndata: [DONE]\n\n",
        ] {
            let bytes = format!("{terminal}{tail}");
            let error = stream::decode(
                &mut BufReader::new(bytes.as_bytes()),
                false,
                None,
                &mut |_| panic!("Final only"),
            )
            .err()
            .unwrap();
            assert!(!provider::is_output_limit(&error));
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = test_config(&listener);
        let server = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let _ = mock_request(&mut wire);
            mock_response(&mut wire, "503 Unavailable", "{}");
        });
        let error = ask(&config, "Hello").unwrap_err();
        server.join().unwrap();
        assert!(error.to_string().contains("503"));
    }

    #[test]
    fn f3_recovery_obeys_context_ceiling_and_total_deadline() {
        let deadline = Instant::now() + recovery::TURN_TIMEOUT;
        let original = json!({"max_tokens":512,"messages":[]});
        for budget in [
            ContextBudget::new(1200, 512, 512),
            ContextBudget::new(100, 512, 512),
        ] {
            let mut body = original.clone();
            assert!(!recovery::raise_output(&mut body, &budget, deadline));
            assert_eq!(body, original);
        }
        let budget = ContextBudget::new(8192, 512, 512);
        let mut body = original.clone();
        assert!(!recovery::raise_output(
            &mut body,
            &budget,
            Instant::now() + Duration::from_secs(119)
        ));
        assert_eq!(body, original);
        assert!(recovery::raise_output(&mut body, &budget, deadline));
        assert!(!recovery::raise_output(&mut body, &budget, deadline));
        assert!(recovery::remaining(Instant::now() - Duration::from_secs(1)).is_err());
        assert_eq!(
            recovery::remaining(deadline).unwrap(),
            Duration::from_secs(120)
        );
    }
}
