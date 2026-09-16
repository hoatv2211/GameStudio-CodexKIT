use game_studio_backend::model::TaskEventKind;
use game_studio_backend::runtime::{
    EventSink, ProviderChatAdapter, ProviderChatMessage, ProviderChatRequest, ProviderToolBroker,
    ProviderToolInvocation, ProviderToolResult, RuntimeHandle,
};
use game_studio_backend::tool_broker::ToolCall;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct RecordingBroker {
    calls: Arc<Mutex<Vec<(String, String)>>>,
}

struct CancellingBroker {
    calls: Arc<Mutex<Vec<String>>>,
    cancel: Arc<Mutex<Option<RuntimeHandle>>>,
}

struct CancelledResultBroker {
    calls: Arc<Mutex<Vec<String>>>,
}

impl ProviderToolBroker for CancelledResultBroker {
    fn invoke(&self, invocation: ProviderToolInvocation) -> ProviderToolResult {
        self.calls.lock().unwrap().push(invocation.call_id);
        ProviderToolResult::failed("task_cancelled", "The task was cancelled.")
    }
}

impl ProviderToolBroker for CancellingBroker {
    fn invoke(&self, invocation: ProviderToolInvocation) -> ProviderToolResult {
        self.calls.lock().unwrap().push(invocation.call_id);
        if let Some(handle) = self.cancel.lock().unwrap().as_ref() {
            handle.cancel().unwrap();
        }
        ProviderToolResult::success(serde_json::json!({"ok": true}))
    }
}

impl ProviderToolBroker for RecordingBroker {
    fn invoke(&self, invocation: ProviderToolInvocation) -> ProviderToolResult {
        let name = invocation.call.name().as_str().to_owned();
        self.calls
            .lock()
            .unwrap()
            .push((invocation.call_id.clone(), name));
        match invocation.call {
            ToolCall::ListProjectFiles(_) => ProviderToolResult::success(serde_json::json!({
                "entries": [{"path": "src/lib.rs", "kind": "file", "bytes": 12}]
            })),
            ToolCall::ReadProjectText(_) => {
                ProviderToolResult::denied("approval_denied", "The read was denied.")
            }
            _ => ProviderToolResult::failed("unexpected_tool", "Unexpected test tool."),
        }
    }
}

fn request(port: u16) -> ProviderChatRequest {
    ProviderChatRequest {
        task_id: "task".into(),
        session_id: "session".into(),
        endpoint: format!("http://127.0.0.1:{port}/v1"),
        model: "test".into(),
        credential: Some("super-secret".into()),
        messages: vec![ProviderChatMessage::user("hello")],
        timeout_ms: 2_000,
    }
}

fn fixture_server(body: &'static str) -> u16 {
    fixture_server_status("200 OK", body)
}

fn fixture_server_status(status: &'static str, body: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = [0u8; 4096];
        let _ = socket.read(&mut request);
        let response = format!("HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
        socket.write_all(response.as_bytes()).unwrap();
    });
    port
}

fn read_json_request(socket: &mut std::net::TcpStream) -> serde_json::Value {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    loop {
        let read = socket.read(&mut chunk).unwrap();
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        if let (Some(start), Some(end)) = (
            bytes.iter().position(|byte| *byte == b'{'),
            bytes.iter().rposition(|byte| *byte == b'}'),
        ) {
            if end > start {
                if let Ok(value) = serde_json::from_slice(&bytes[start..=end]) {
                    return value;
                }
            }
        }
        let Some(header_offset) = bytes.windows(4).position(|window| window == b"\r\n\r\n") else {
            continue;
        };
        let header_end = header_offset + 4;
        let headers = String::from_utf8_lossy(&bytes[..header_end]);
        let Some(length) = headers.lines().find_map(|line| {
            line.split_once(':').and_then(|(name, value)| {
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
        }) else {
            continue;
        };
        while bytes.len() < header_end + length {
            let read = socket.read(&mut chunk).unwrap();
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..read]);
        }
        if let Ok(value) = serde_json::from_slice(&bytes[header_end..header_end + length]) {
            return value;
        }
    }
    panic!(
        "fixture request did not contain JSON: {}",
        String::from_utf8_lossy(&bytes)
    );
}

fn multi_round_server(bodies: Vec<String>) -> (u16, mpsc::Receiver<serde_json::Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (payload_tx, payload_rx) = mpsc::channel();
    std::thread::spawn(move || {
        for body in bodies {
            let (mut socket, _) = listener.accept().unwrap();
            payload_tx.send(read_json_request(&mut socket)).unwrap();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).unwrap();
        }
    });
    (port, payload_rx)
}

fn wait_cancelled(events: &Arc<Mutex<Vec<game_studio_backend::model::TaskEvent>>>) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if events
            .lock()
            .unwrap()
            .last()
            .is_some_and(|event| matches!(event.kind, TaskEventKind::TaskCancelled))
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("provider events did not cancel");
}

fn wait(events: &Arc<Mutex<Vec<game_studio_backend::model::TaskEvent>>>) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if events.lock().unwrap().last().is_some_and(|event| {
            matches!(
                event.kind,
                TaskEventKind::TaskCompleted | TaskEventKind::TaskFailed { .. }
            )
        }) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("provider events did not finish");
}

#[test]
fn provider_request_does_not_serialize_credential() {
    let request = request(1234);
    let text = serde_json::to_string(&request).unwrap();
    assert!(!text.contains("super-secret"));
    assert!(ProviderChatAdapter::new().validate(&request).is_ok());
}

#[test]
fn provider_accepts_multiline_skill_context_but_rejects_unsafe_controls() {
    let mut multiline = request(1234);
    multiline.messages.insert(
        0,
        ProviderChatMessage {
            role: "system".into(),
            content: "# Selected skill\n\nFollow the workflow.\tKeep evidence.".into(),
        },
    );
    assert!(ProviderChatAdapter::new().validate(&multiline).is_ok());

    multiline.messages[0].content.push('\0');
    assert_eq!(
        ProviderChatAdapter::new()
            .validate(&multiline)
            .unwrap_err()
            .code,
        "provider_request"
    );
}

#[test]
fn streams_multiline_assistant_content() {
    let port = fixture_server(
        "data: {\"choices\":[{\"delta\":{\"content\":\"line one\\nline two\"}}]}\n\ndata: [DONE]\n\n",
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::new()
        .start(
            request(port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait(&events);
    assert!(events.lock().unwrap().iter().any(
        |event| matches!(&event.kind, TaskEventKind::AssistantDelta { text } if text == "line one\nline two")
    ));
}

#[test]
fn streams_multiple_text_deltas_and_blocks_tools() {
    let port = fixture_server("data: {\"choices\":[{\"delta\":{\"content\":\"Hello \"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"world\",\"tool_calls\":[{\"id\":\"1\"}]}}]}\n\ndata: [DONE]\n\n");
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let sink: EventSink = Arc::new(move |event| sink_events.lock().unwrap().push(event));
    let _handle = ProviderChatAdapter::new()
        .start(request(port), sink)
        .unwrap();
    wait(&events);
    let events = events.lock().unwrap();
    assert!(events.iter().any(
        |event| matches!(&event.kind, TaskEventKind::AssistantDelta { text } if text == "Hello ")
    ));
    assert!(events.iter().any(
        |event| matches!(&event.kind, TaskEventKind::AssistantDelta { text } if text == "world")
    ));
    assert!(events.iter().any(|event| matches!(&event.kind, TaskEventKind::RuntimeWarning { code, .. } if code == "tool_execution_blocked")));
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCompleted
    ));
}

#[test]
fn sends_complete_multi_turn_openai_payload() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (payload_tx, payload_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let read = socket.read(&mut chunk).unwrap();
            bytes.extend_from_slice(&chunk[..read]);
            if bytes.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        let header_end = bytes
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .unwrap()
            + 4;
        let headers = String::from_utf8_lossy(&bytes[..header_end]);
        let length = headers
            .lines()
            .find_map(|line| {
                line.split_once(':').and_then(|(name, value)| {
                    name.eq_ignore_ascii_case("content-length")
                        .then_some(value.trim())
                })
            })
            .unwrap()
            .parse::<usize>()
            .unwrap();
        while bytes.len() < header_end + length {
            let read = socket.read(&mut chunk).unwrap();
            bytes.extend_from_slice(&chunk[..read]);
        }
        payload_tx
            .send(bytes[header_end..header_end + length].to_vec())
            .unwrap();
        let body = "data: [DONE]\n\n";
        let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        socket.write_all(response.as_bytes()).unwrap();
    });
    let mut req = request(port);
    req.messages = vec![
        ProviderChatMessage {
            role: "system".into(),
            content: "system".into(),
        },
        ProviderChatMessage::user("first"),
        ProviderChatMessage {
            role: "assistant".into(),
            content: "answer".into(),
        },
        ProviderChatMessage::user("second"),
    ];
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::new()
        .start(
            req,
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    let payload: serde_json::Value =
        serde_json::from_slice(&payload_rx.recv_timeout(Duration::from_secs(2)).unwrap()).unwrap();
    assert_eq!(payload["model"], "test");
    assert_eq!(payload["stream"], true);
    assert_eq!(payload["messages"].as_array().unwrap().len(), 4);
    wait(&events);
}

#[test]
fn refuses_redirect_without_contacting_redirect_target() {
    let target = TcpListener::bind("127.0.0.1:0").unwrap();
    target.set_nonblocking(true).unwrap();
    let target_port = target.local_addr().unwrap().port();
    let source = TcpListener::bind("127.0.0.1:0").unwrap();
    let source_port = source.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut socket, _) = source.accept().unwrap();
        let mut read = [0u8; 4096];
        let _ = socket.read(&mut read);
        let response = format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{target_port}/redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        socket.write_all(response.as_bytes()).unwrap();
    });
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::new()
        .start(
            request(source_port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait(&events);
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        matches!(&events.lock().unwrap().last().unwrap().kind, TaskEventKind::TaskFailed { code, .. } if code == "provider_redirect")
    );
    assert!(
        matches!(target.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
}

#[test]
fn bounds_timeout_and_oversize_streams() {
    let timeout = TcpListener::bind("127.0.0.1:0").unwrap();
    let timeout_port = timeout.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut socket, _) = timeout.accept().unwrap();
        let mut read = [0u8; 4096];
        let _ = socket.read(&mut read);
        std::thread::sleep(Duration::from_secs(1));
    });
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let mut timeout_request = request(timeout_port);
    timeout_request.timeout_ms = 250;
    let _handle = ProviderChatAdapter::new()
        .start(
            timeout_request,
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait(&events);
    assert!(
        matches!(&events.lock().unwrap().last().unwrap().kind, TaskEventKind::TaskFailed { code, .. } if code == "provider_timeout")
    );

    let oversized = TcpListener::bind("127.0.0.1:0").unwrap();
    let oversized_port = oversized.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut socket, _) = oversized.accept().unwrap();
        let mut read = [0u8; 4096];
        let _ = socket.read(&mut read);
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: 4194305\r\nConnection: close\r\n\r\n").unwrap();
    });
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::new()
        .start(
            request(oversized_port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait(&events);
    assert!(
        matches!(&events.lock().unwrap().last().unwrap().kind, TaskEventKind::TaskFailed { code, .. } if code == "response_bounds")
    );

    let long_line = format!("data: {}\n", "x".repeat(256 * 1024));
    let port = fixture_server(Box::leak(long_line.into_boxed_str()));
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::new()
        .start(
            request(port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait(&events);
    assert!(
        matches!(&events.lock().unwrap().last().unwrap().kind, TaskEventKind::TaskFailed { code, .. } if code == "stream_bounds")
    );
}

#[test]
fn cancel_race_preserves_fifo_and_allows_reentrant_sink() {
    let port = fixture_server(
        "data: {\"choices\":[{\"delta\":{\"content\":\"racy\"}}]}\n\ndata: [DONE]\n\n",
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let (delta_tx, delta_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let release_rx = Arc::new(Mutex::new(release_rx));
    let sink_events = events.clone();
    let sink_release_rx = release_rx.clone();
    let sink: EventSink = Arc::new(move |event| {
        if matches!(event.kind, TaskEventKind::AssistantDelta { .. }) {
            delta_tx.send(()).unwrap();
            sink_release_rx.lock().unwrap().recv().unwrap();
        }
        sink_events.lock().unwrap().push(event);
    });
    let handle = ProviderChatAdapter::new()
        .start(request(port), sink)
        .unwrap();
    delta_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    handle.cancel().unwrap();
    release_tx.send(()).unwrap();
    wait_cancelled(&events);
    let events = events.lock().unwrap();
    let cancelled = events
        .iter()
        .position(|event| matches!(event.kind, TaskEventKind::TaskCancelled))
        .unwrap();
    assert!(!events[cancelled + 1..].iter().any(|event| matches!(
        event.kind,
        TaskEventKind::AssistantDelta { .. }
            | TaskEventKind::RuntimeWarning { .. }
            | TaskEventKind::TaskCompleted
            | TaskEventKind::TaskFailed { .. }
    )));
}

#[test]
fn reentrant_sink_can_cancel_without_deadlock_or_late_output() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (respond_tx, respond_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut read = [0u8; 4096];
        let _ = socket.read(&mut read);
        respond_rx.recv().unwrap();
        let body = "data: {\"choices\":[{\"delta\":{\"content\":\"once\"}}]}\n\ndata: [DONE]\n\n";
        let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        socket.write_all(response.as_bytes()).unwrap();
    });
    let events = Arc::new(Mutex::new(Vec::new()));
    let handle_slot = Arc::new(Mutex::new(None::<RuntimeHandle>));
    let sink_events = events.clone();
    let sink_handle = handle_slot.clone();
    let sink: EventSink = Arc::new(move |event| {
        if matches!(event.kind, TaskEventKind::AssistantDelta { .. }) {
            sink_handle
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .cancel()
                .unwrap();
        }
        sink_events.lock().unwrap().push(event);
    });
    let handle = ProviderChatAdapter::new()
        .start(request(port), sink)
        .unwrap();
    *handle_slot.lock().unwrap() = Some(handle);
    respond_tx.send(()).unwrap();
    wait_cancelled(&events);
    let events = events.lock().unwrap();
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCancelled
    ));
    assert!(events
        .windows(2)
        .all(|pair| pair[0].sequence < pair[1].sequence));
}

#[test]
fn emitted_persistent_events_do_not_contain_credential() {
    let secret = "persistent-secret-literal";
    let port = fixture_server("data: [DONE]\n\n");
    let directory = tempfile::tempdir().unwrap();
    let events_path = directory.path().join("events.jsonl");
    let mut req = request(port);
    req.credential = Some(secret.into());
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let output = events_path.clone();
    let _handle = ProviderChatAdapter::new()
        .start(
            req,
            Arc::new(move |event| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&output)
                    .unwrap()
                    .write_all(format!("{}\n", serde_json::to_string(&event).unwrap()).as_bytes())
                    .unwrap();
                sink_events.lock().unwrap().push(event);
            }),
        )
        .unwrap();
    wait(&events);
    for entry in std::fs::read_dir(directory.path()).unwrap() {
        assert!(!std::fs::read_to_string(entry.unwrap().path())
            .unwrap()
            .contains(secret));
    }
}

#[test]
fn malformed_stream_fails_without_echoing_body() {
    let port = fixture_server("data: this-is-not-json\n\n");
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::new()
        .start_chat(
            request(port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait(&events);
    assert!(
        matches!(events.lock().unwrap().last().unwrap().kind, TaskEventKind::TaskFailed { ref code, .. } if code == "stream_malformed")
    );
}

#[test]
fn redacts_auth_and_rate_limit_responses() {
    for (status, expected) in [
        ("401 Unauthorized", "provider_auth"),
        ("429 Too Many Requests", "provider_rate_limit"),
    ] {
        let port = fixture_server_status(status, "credential=super-secret");
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink_events = events.clone();
        let _handle = ProviderChatAdapter::new()
            .start_chat(
                request(port),
                Arc::new(move |event| sink_events.lock().unwrap().push(event)),
            )
            .unwrap();
        wait(&events);
        let events = events.lock().unwrap();
        assert!(
            matches!(&events.last().unwrap().kind, TaskEventKind::TaskFailed { code, message } if code == expected && !message.contains("super-secret"))
        );
    }
}

#[test]
fn classifies_provider_service_failures_without_echoing_body() {
    let port = fixture_server_status("503 Service Unavailable", "auth_unavailable=super-secret");
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::new()
        .start_chat(
            request(port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    wait(&events);
    assert!(matches!(
        &events.lock().unwrap().last().unwrap().kind,
        TaskEventKind::TaskFailed { code, message }
            if code == "provider_unavailable"
                && message.contains("HTTP 503")
                && !message.contains("super-secret")
    ));
}

#[test]
fn cancellation_is_idempotent_and_blocks_late_stream_output() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = [0u8; 4096];
        let _ = socket.read(&mut request);
        std::thread::sleep(Duration::from_millis(250));
        let body = "data: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n\ndata: [DONE]\n\n";
        let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
        let _ = socket.write_all(response.as_bytes());
    });
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let handle = ProviderChatAdapter::new()
        .start_chat(
            request(port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    handle.cancel().unwrap();
    handle.cancel().unwrap();
    wait_cancelled(&events);
    std::thread::sleep(Duration::from_millis(350));
    assert!(!events.lock().unwrap().iter().any(
        |event| matches!(&event.kind, TaskEventKind::AssistantDelta { text } if text == "late")
    ));
}

#[test]
fn advertises_only_the_static_broker_catalog() {
    let listener_payload = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let capture_port = listener.local_addr().unwrap().port();
        let (payload_tx, payload_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            payload_tx.send(read_json_request(&mut socket)).unwrap();
            let body = "data: [DONE]\n\n";
            let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            socket.write_all(response.as_bytes()).unwrap();
        });
        (capture_port, payload_rx)
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::new()
        .start(
            request(listener_payload.0),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    let payload = listener_payload
        .1
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    let names = payload["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "list_project_files",
            "read_project_text",
            "write_project_text",
            "run_project_check"
        ]
    );
    assert_eq!(payload["tool_choice"], "auto");
    assert!(!payload.to_string().contains("super-secret"));
    wait(&events);
}

#[test]
fn fragmented_calls_execute_in_order_and_continue_with_structured_results() {
    let first = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Checking.\",\"tool_calls\":[",
        "{\"index\":0,\"id\":\"call_\",\"type\":\"function\",\"function\":{\"name\":\"list_project_\",\"arguments\":\"{\\\"pre\"}},",
        "{\"index\":1,\"id\":\"read_\",\"type\":\"function\",\"function\":{\"name\":\"read_project_\",\"arguments\":\"{\\\"pa\"}}]}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[",
        "{\"index\":0,\"id\":\"one\",\"function\":{\"name\":\"files\",\"arguments\":\"fix\\\":\\\"src\\\",\\\"depth\\\":1}\"}},",
        "{\"index\":1,\"id\":\"two\",\"function\":{\"name\":\"text\",\"arguments\":\"th\\\":\\\"README.md\\\"}\"}}]}}]}\n\n",
        "data: [DONE]\n\n"
    )
    .to_string();
    let second =
        "data: {\"choices\":[{\"delta\":{\"content\":\"Finished.\"}}]}\n\ndata: [DONE]\n\n"
            .to_string();
    let (port, payloads) = multi_round_server(vec![first, second]);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let broker = Arc::new(RecordingBroker {
        calls: calls.clone(),
    });
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::with_broker(broker)
        .start(
            request(port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();

    let first_payload = payloads.recv_timeout(Duration::from_secs(2)).unwrap();
    let second_payload = payloads.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(first_payload["messages"].as_array().unwrap().len(), 1);
    let messages = second_payload["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["content"], "Checking.");
    assert_eq!(messages[1]["tool_calls"][0]["id"], "call_one");
    assert_eq!(
        messages[1]["tool_calls"][0]["function"]["arguments"],
        r#"{"prefix":"src","depth":1}"#
    );
    assert_eq!(messages[2]["role"], "tool");
    assert_eq!(messages[2]["tool_call_id"], "call_one");
    let first_result: serde_json::Value =
        serde_json::from_str(messages[2]["content"].as_str().unwrap()).unwrap();
    assert_eq!(first_result["status"], "success");
    assert_eq!(first_result["data"]["entries"][0]["path"], "src/lib.rs");
    let denied: serde_json::Value =
        serde_json::from_str(messages[3]["content"].as_str().unwrap()).unwrap();
    assert_eq!(denied["status"], "denied");
    assert_eq!(denied["code"], "approval_denied");
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        [
            ("call_one".into(), "list_project_files".into()),
            ("read_two".into(), "read_project_text".into())
        ]
    );
    wait(&events);
    let events = events.lock().unwrap();
    assert!(events.iter().any(
        |event| matches!(&event.kind, TaskEventKind::AssistantDelta { text } if text == "Finished.")
    ));
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCompleted
    ));
}

#[test]
fn malformed_or_unknown_calls_fail_closed_before_broker_invocation() {
    for (fragment, expected_code) in [
        (
            "{\"index\":0,\"id\":\"call\",\"type\":\"function\",\"function\":{\"name\":\"shell\",\"arguments\":\"{}\"}}",
            "tool_unknown",
        ),
        (
            "{\"index\":0,\"type\":\"function\",\"function\":{\"name\":\"list_project_files\",\"arguments\":\"{}\"}}",
            "tool_call_missing_id",
        ),
        (
            "{\"index\":0,\"id\":\"call\",\"type\":\"function\",\"function\":{\"name\":\"list_project_files\",\"arguments\":\"{\\\"unknown\\\":true}\"}}",
            "tool_arguments_invalid",
        ),
    ] {
        let body = format!(
            "data: {{\"choices\":[{{\"delta\":{{\"tool_calls\":[{fragment}]}}}}]}}\n\ndata: [DONE]\n\n"
        );
        let (port, _payloads) = multi_round_server(vec![body]);
        let calls = Arc::new(Mutex::new(Vec::new()));
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink_events = events.clone();
        let _handle = ProviderChatAdapter::with_broker(Arc::new(RecordingBroker {
            calls: calls.clone(),
        }))
        .start(
            request(port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
        wait(&events);
        assert!(
            matches!(&events.lock().unwrap().last().unwrap().kind, TaskEventKind::TaskFailed { code, .. } if code == expected_code),
            "expected {expected_code}"
        );
        assert!(calls.lock().unwrap().is_empty());
    }
}

#[test]
fn tool_call_and_round_budgets_terminate_without_extra_invocation() {
    let five_calls = (0..5)
        .map(|index| format!("{{\"index\":{index},\"id\":\"call-{index}\",\"type\":\"function\",\"function\":{{\"name\":\"list_project_files\",\"arguments\":\"{{}}\"}}}}"))
        .collect::<Vec<_>>()
        .join(",");
    let (port, payloads) = multi_round_server(vec![format!(
        "data: {{\"choices\":[{{\"delta\":{{\"tool_calls\":[{five_calls}]}}}}]}}\n\ndata: [DONE]\n\n"
    )]);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::with_broker(Arc::new(RecordingBroker {
        calls: calls.clone(),
    }))
    .start(
        request(port),
        Arc::new(move |event| sink_events.lock().unwrap().push(event)),
    )
    .unwrap();
    let _payloads = payloads;
    wait(&events);
    assert!(matches!(
        &events.lock().unwrap().last().unwrap().kind,
        TaskEventKind::TaskFailed { code, .. } if code == "tool_response_budget_exhausted"
    ));
    assert!(calls.lock().unwrap().is_empty());

    let rounds = (0..9)
        .map(|round| format!("data: {{\"choices\":[{{\"delta\":{{\"tool_calls\":[{{\"index\":0,\"id\":\"round-{round}\",\"type\":\"function\",\"function\":{{\"name\":\"list_project_files\",\"arguments\":\"{{}}\"}}}}]}}}}]}}\n\ndata: [DONE]\n\n"))
        .collect::<Vec<_>>();
    let (port, payloads2) = multi_round_server(rounds);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::with_broker(Arc::new(RecordingBroker {
        calls: calls.clone(),
    }))
    .start(
        request(port),
        Arc::new(move |event| sink_events.lock().unwrap().push(event)),
    )
    .unwrap();
    let _payloads2 = payloads2;
    wait(&events);
    assert!(matches!(
        &events.lock().unwrap().last().unwrap().kind,
        TaskEventKind::TaskFailed { code, .. } if code == "tool_round_budget_exhausted"
    ));
    assert_eq!(calls.lock().unwrap().len(), 8);
}

#[test]
fn cancellation_between_sequential_calls_stops_the_next_broker_invocation() {
    let body = concat!(
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[",
        "{\"index\":0,\"id\":\"one\",\"type\":\"function\",\"function\":{\"name\":\"list_project_files\",\"arguments\":\"{}\"}},",
        "{\"index\":1,\"id\":\"two\",\"type\":\"function\",\"function\":{\"name\":\"list_project_files\",\"arguments\":\"{}\"}}]}}]}\n\n",
        "data: [DONE]\n\n"
    );
    let (port, payloads) = multi_round_server(vec![body.to_string()]);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let handle_slot = Arc::new(Mutex::new(None::<RuntimeHandle>));
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let broker = Arc::new(CancellingBroker {
        calls: calls.clone(),
        cancel: handle_slot.clone(),
    });
    let handle = ProviderChatAdapter::with_broker(broker)
        .start(
            request(port),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
    *handle_slot.lock().unwrap() = Some(handle);
    let _payloads = payloads;
    wait_cancelled(&events);
    assert_eq!(calls.lock().unwrap().as_slice(), ["one"]);
    assert!(matches!(
        events.lock().unwrap().last().unwrap().kind,
        TaskEventKind::TaskCancelled
    ));
}

#[test]
fn cancelled_broker_result_stops_follow_up_provider_round() {
    let (port, payloads) = multi_round_server(vec![
        concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[",
            "{\"index\":0,\"id\":\"cancelled\",\"type\":\"function\",\"function\":{\"name\":\"list_project_files\",\"arguments\":\"{}\"}}]}}]}\n\n",
            "data: [DONE]\n\n"
        )
        .to_string(),
        "data: {\"choices\":[{\"delta\":{\"content\":\"must not be requested\"}}]}\n\ndata: [DONE]\n\n"
            .to_string(),
    ]);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let _handle = ProviderChatAdapter::with_broker(Arc::new(CancelledResultBroker {
        calls: calls.clone(),
    }))
    .start(
        request(port),
        Arc::new(move |event| sink_events.lock().unwrap().push(event)),
    )
    .unwrap();

    wait_cancelled(&events);
    assert_eq!(calls.lock().unwrap().as_slice(), ["cancelled"]);
    assert!(payloads.recv_timeout(Duration::from_secs(2)).is_ok());
    assert!(payloads.recv_timeout(Duration::from_millis(150)).is_err());
    assert!(matches!(
        events.lock().unwrap().last().unwrap().kind,
        TaskEventKind::TaskCancelled
    ));
}
