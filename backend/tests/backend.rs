use game_studio_backend::backend::{
    CancelTaskRequest, CreateSessionRequest, CreateWorkPacketRequest, GameStudioBackend,
    RegisterProjectRequest, RespondToolApprovalRequest, SessionRequest, StartTaskRequest,
    StartWorkPacketRequest, UpdateSettingsRequest, WorkPacketRequest,
};
use game_studio_backend::model::TaskStatus;
use game_studio_backend::state::IdeaInput;
use sha2::Digest;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn read_http_request(stream: &mut TcpStream) {
    let mut request = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let read = stream.read(&mut chunk).unwrap();
        assert!(read > 0, "fake provider closed before request headers");
        request.extend_from_slice(&chunk[..read]);
        if let Some(end) = request.windows(4).position(|window| window == b"\r\n\r\n") {
            break end + 4;
        }
        assert!(
            request.len() <= 128 * 1024,
            "fake provider request headers too large"
        );
    };
    let content_length = request[..header_end]
        .split(|byte| *byte == b'\n')
        .find_map(|line| {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let colon = line.iter().position(|byte| *byte == b':')?;
            let (name, value) = line.split_at(colon);
            name.eq_ignore_ascii_case(b"content-length")
                .then(|| {
                    std::str::from_utf8(&value[1..])
                        .ok()?
                        .trim()
                        .parse::<usize>()
                        .ok()
                })
                .flatten()
        })
        .unwrap_or(0);
    while request.len() < header_end.saturating_add(content_length) {
        let read = stream.read(&mut chunk).unwrap();
        assert!(read > 0, "fake provider closed before request body");
        request.extend_from_slice(&chunk[..read]);
    }
}

fn fake_provider_server(bodies: Vec<String>) -> (u16, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        for body in bodies {
            let (mut stream, _) = listener.accept().unwrap();
            read_http_request(&mut stream);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (port, server)
}

fn counting_provider_server(
    bodies: Vec<String>,
    request_count: Arc<AtomicUsize>,
) -> (u16, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(2);
        for body in bodies {
            let (mut stream, _) = loop {
                match listener.accept() {
                    Ok(value) => break value,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        if Instant::now() >= deadline {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("counting provider accept failed: {error}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            request_count.fetch_add(1, Ordering::SeqCst);
            read_http_request(&mut stream);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (port, server)
}

fn provider_tool_call_body(call_id: &str, name: &str, arguments: serde_json::Value) -> String {
    let payload = serde_json::json!({
        "choices": [{
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "id": call_id,
                    "type": "function",
                    "function": {
                        "name": name,
                        "arguments": serde_json::to_string(&arguments).unwrap(),
                    }
                }]
            }
        }]
    });
    format!("data: {payload}\n\ndata: [DONE]\n\n")
}

fn provider_final_body(text: &str) -> String {
    let payload = serde_json::json!({"choices": [{"delta": {"content": text}}]});
    format!("data: {payload}\n\ndata: [DONE]\n\n")
}

struct FacadeFixture {
    data: tempfile::TempDir,
    project: std::path::PathBuf,
    backend: GameStudioBackend,
    session: game_studio_backend::backend::SessionView,
    provider_id: String,
    events: Arc<Mutex<Vec<game_studio_backend::model::TaskEvent>>>,
}

impl FacadeFixture {
    fn new(port: u16) -> Self {
        use game_studio_backend::state::ProviderInput;

        let data = tempfile::tempdir().unwrap();
        let project = data.path().join("project");
        std::fs::create_dir_all(project.join("Assets")).unwrap();
        std::fs::create_dir_all(project.join("ProjectSettings")).unwrap();
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(
            project.join("ProjectSettings/ProjectVersion.txt"),
            "m_EditorVersion: 6000.3.10f1",
        )
        .unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&project)
            .status()
            .unwrap()
            .success());

        let events = Arc::new(Mutex::new(Vec::new()));
        let sink_events = events.clone();
        let mut backend = GameStudioBackend::open(
            data.path(),
            Arc::new(move |event| sink_events.lock().unwrap().push(event)),
        )
        .unwrap();
        let registered = backend
            .register_project(RegisterProjectRequest {
                path: project.display().to_string(),
            })
            .unwrap();
        let provider_id = backend
            .save_provider(ProviderInput {
                name: "Fake".into(),
                base_url: format!("http://127.0.0.1:{port}/v1"),
                model: "fake-model".into(),
                protocol: "openai-compatible".into(),
            })
            .unwrap()
            .id;
        let session = backend
            .create_session(CreateSessionRequest {
                project_id: registered.id,
                title: "Facade E2E".into(),
                runtime: "openai-compatible".into(),
                locale: "en-US".into(),
            })
            .unwrap();
        Self {
            data,
            project,
            backend,
            session,
            provider_id,
            events,
        }
    }

    fn start(&mut self, prompt: &str) -> game_studio_backend::backend::TaskStarted {
        self.backend
            .start_task(StartTaskRequest {
                session_id: self.session.id.clone(),
                prompt: prompt.into(),
                model: None,
                provider_id: Some(self.provider_id.clone()),
                credential: None,
                skill_ids: None,
            })
            .unwrap()
    }

    fn durable_events(&self, task_id: &str) -> Vec<game_studio_backend::model::TaskEvent> {
        use game_studio_backend::storage::Storage;

        Storage::new(self.data.path())
            .read_events(&self.session.id)
            .unwrap()
            .into_iter()
            .filter(|event| event.task_id == task_id)
            .collect()
    }

    fn tool_receipts(&self, task_id: &str) -> Vec<serde_json::Value> {
        let path = self
            .data
            .path()
            .join("sessions")
            .join(&self.session.id)
            .join("tool-receipts.jsonl");
        let text = std::fs::read_to_string(path).unwrap_or_default();
        text.lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|receipt| receipt["taskId"] == task_id)
            .collect()
    }
}

fn wait_for_event<T>(
    events: &Arc<Mutex<Vec<game_studio_backend::model::TaskEvent>>>,
    message: &str,
    find: impl Fn(&game_studio_backend::model::TaskEvent) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(found) = events.lock().unwrap().iter().find_map(&find) {
            return found;
        }
        assert!(Instant::now() < deadline, "{message}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_terminal(
    events: &Arc<Mutex<Vec<game_studio_backend::model::TaskEvent>>>,
    task_id: &str,
) {
    use game_studio_backend::model::TaskEventKind;

    wait_for_event(events, "fake provider task did not terminate", |event| {
        (event.task_id == task_id
            && matches!(
                event.kind,
                TaskEventKind::TaskCompleted
                    | TaskEventKind::TaskFailed { .. }
                    | TaskEventKind::TaskCancelled
            ))
        .then_some(())
    });
}

fn wait_for_approval(
    events: &Arc<Mutex<Vec<game_studio_backend::model::TaskEvent>>>,
    task_id: &str,
) -> (String, String, u64) {
    use game_studio_backend::model::TaskEventKind;

    wait_for_event(events, "fake provider did not request approval", |event| {
        if event.task_id != task_id {
            return None;
        }
        match &event.kind {
            TaskEventKind::ApprovalRequested {
                approval_id: Some(approval_id),
                plan_digest: Some(plan_digest),
                revision: Some(revision),
                ..
            } => Some((approval_id.clone(), plan_digest.clone(), *revision)),
            _ => None,
        }
    })
}

fn wait_for_approval_count(
    events: &Arc<Mutex<Vec<game_studio_backend::model::TaskEvent>>>,
    task_id: &str,
    count: usize,
) -> (String, String, u64) {
    use game_studio_backend::model::TaskEventKind;

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(approval) = events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.task_id == task_id)
            .filter_map(|event| match &event.kind {
                TaskEventKind::ApprovalRequested {
                    approval_id: Some(approval_id),
                    plan_digest: Some(plan_digest),
                    revision: Some(revision),
                    ..
                } => Some((approval_id.clone(), plan_digest.clone(), *revision)),
                _ => None,
            })
            .nth(count.saturating_sub(1))
        {
            return approval;
        }
        assert!(
            Instant::now() < deadline,
            "fake provider approval count not reached"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn respond_to_approval(
    fixture: &FacadeFixture,
    started: &game_studio_backend::backend::TaskStarted,
    approval: (String, String, u64),
    choice: &str,
) {
    fixture
        .backend
        .respond_tool_approval(RespondToolApprovalRequest {
            approval_id: approval.0,
            task_id: started.task_id.clone(),
            session_id: fixture.session.id.clone(),
            project_id: fixture.session.project_id.clone(),
            plan_digest: approval.1,
            revision: approval.2,
            choice: choice.into(),
        })
        .unwrap();
}

fn assert_normalized_durable_events(
    fixture: &FacadeFixture,
    task_id: &str,
) -> Vec<game_studio_backend::model::TaskEvent> {
    let events = fixture.durable_events(task_id);
    assert!(!events.is_empty());
    for (index, event) in events.iter().enumerate() {
        assert!(event.validate().is_ok());
        assert_eq!(event.task_id, task_id);
        assert_eq!(event.session_id, fixture.session.id);
        assert_eq!(event.runtime, "openai-compatible");
        assert_eq!(event.sequence, index as u64 + 1);
    }
    events
}

fn valid_recovery_snapshot() -> game_studio_backend::model::SessionSnapshot {
    use game_studio_backend::model::{SessionSnapshot, TaskStatus};
    SessionSnapshot {
        schema_version: 2,
        id: "session-recovery".into(),
        project_id: "project".into(),
        title: "Recovery".into(),
        runtime: "codex-cli".into(),
        locale: "en-US".into(),
        created_at: "2026-09-09T00:00:00Z".into(),
        updated_at: "2026-09-09T00:00:01Z".into(),
        status: TaskStatus::Running,
        active_task_id: Some("task-recovery".into()),
        thread_id: Some("thread-recovery".into()),
        revision: 1,
        pinned_at: None,
        unread: false,
        archived_at: None,
        forked_from_session_id: None,
        pending_fork_thread_id: None,
        messages: vec![],
    }
}

fn seed_recovery_session(
    data: &tempfile::TempDir,
    snapshot: &game_studio_backend::model::SessionSnapshot,
    events: &[game_studio_backend::model::TaskEvent],
) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    use game_studio_backend::{
        model::{SessionIndex, SessionMetadata},
        storage::Storage,
    };
    drop(GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap());
    let storage = Storage::new(data.path());
    storage.write_session_snapshot(snapshot).unwrap();
    storage.write_session_results(&snapshot.id, &[]).unwrap();
    storage
        .write_session_index(&SessionIndex {
            schema_version: 2,
            sessions: vec![SessionMetadata {
                id: snapshot.id.clone(),
                created_at: snapshot.created_at.clone(),
                updated_at: snapshot.updated_at.clone(),
                status: snapshot.status.clone(),
            }],
        })
        .unwrap();
    for event in events {
        storage.append_event(event).unwrap();
    }
    [
        data.path().join("sessions/index.json"),
        data.path()
            .join("sessions")
            .join(&snapshot.id)
            .join("snapshot.json"),
        data.path()
            .join("sessions")
            .join(&snapshot.id)
            .join("results.json"),
        data.path()
            .join("sessions")
            .join(&snapshot.id)
            .join("events.jsonl"),
    ]
    .into_iter()
    .filter(|path| path.exists())
    .map(|path| {
        let bytes = std::fs::read(&path).unwrap();
        (path, bytes)
    })
    .collect()
}

fn assert_recovery_rejected_without_mutation(
    data: &tempfile::TempDir,
    sources: &[(std::path::PathBuf, Vec<u8>)],
) {
    assert!(GameStudioBackend::open(data.path(), Arc::new(|_| {})).is_err());
    for (path, before) in sources {
        assert_eq!(
            &std::fs::read(path).unwrap(),
            before,
            "mutated {}",
            path.display()
        );
    }
}

fn registered_session(
    data: &tempfile::TempDir,
) -> (GameStudioBackend, game_studio_backend::backend::SessionView) {
    let project = data.path().join("project");
    std::fs::create_dir_all(project.join("Assets")).unwrap();
    std::fs::create_dir_all(project.join("ProjectSettings")).unwrap();
    std::fs::write(
        project.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1",
    )
    .unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&project)
        .status()
        .unwrap()
        .success());
    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let registered = backend
        .register_project(RegisterProjectRequest {
            path: project.display().to_string(),
        })
        .unwrap();
    let session = backend
        .create_session(CreateSessionRequest {
            project_id: registered.id,
            title: "Retryable".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    (backend, session)
}

fn task_request(session_id: &str, model: Option<&str>) -> StartTaskRequest {
    StartTaskRequest {
        session_id: session_id.into(),
        prompt: "No process should start".into(),
        model: model.map(str::to_owned),
        provider_id: None,
        credential: None,
        skill_ids: None,
    }
}

#[test]
fn rejected_pre_spawn_codex_request_leaves_first_turn_retryable() {
    let data = tempfile::tempdir().unwrap();
    let (mut backend, session) = registered_session(&data);

    assert_eq!(
        backend
            .start_task(task_request(&session.id, Some("--invalid-model")))
            .unwrap_err()
            .code,
        "runtime_request"
    );
    let after_failure = backend.list_sessions().unwrap().remove(0);
    assert_eq!(
        after_failure.status,
        game_studio_backend::model::TaskStatus::Idle
    );
    assert!(after_failure.active_task_id.is_none());
    assert!(after_failure.messages.is_empty());

    assert_eq!(
        backend
            .start_task(task_request(&session.id, Some("--invalid-model")))
            .unwrap_err()
            .code,
        "runtime_request"
    );
    assert_eq!(
        backend
            .send_session_turn(task_request(&session.id, Some("--invalid-model")))
            .unwrap_err()
            .code,
        "resume_unavailable"
    );
}

#[test]
fn queue_persistence_failure_rolls_back_in_memory_session_state() {
    let data = tempfile::tempdir().unwrap();
    let (mut backend, session) = registered_session(&data);
    let snapshot = data
        .path()
        .join("sessions")
        .join(&session.id)
        .join("snapshot.json");
    std::fs::remove_file(&snapshot).unwrap();
    std::fs::create_dir(&snapshot).unwrap();
    let error = backend
        .start_task(task_request(&session.id, None))
        .unwrap_err();
    assert!(matches!(
        error.code.as_str(),
        "state_write" | "state_permission" | "state_unreadable"
    ));
    let current = backend.list_sessions().unwrap().pop().unwrap();
    assert_eq!(current.status, game_studio_backend::model::TaskStatus::Idle);
    assert!(current.active_task_id.is_none());
}

#[test]
fn backend_holds_exclusive_app_data_ownership_for_its_lifetime() {
    let data = tempfile::tempdir().unwrap();
    let first = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let workspace_path = data.path().join("workspace.json");
    let workspace_before = std::fs::read(&workspace_path).unwrap();

    let error = match GameStudioBackend::open(data.path(), Arc::new(|_| {})) {
        Ok(_) => panic!("second backend unexpectedly acquired the same app-data root"),
        Err(error) => error,
    };
    assert_eq!(error.code, "state_lock");
    assert_eq!(std::fs::read(&workspace_path).unwrap(), workspace_before);

    drop(first);
    GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
}

#[test]
fn update_settings_is_strict_validated_and_preserves_workspace_extensions() {
    assert!(serde_json::from_str::<UpdateSettingsRequest>(
        r#"{"locale":"vi-VN","safetyMode":"governed_developer","defaultRuntime":"codex-cli","path":"unsafe"}"#
    )
    .is_err());
    let data = tempfile::tempdir().unwrap();
    let workspace_path = data.path().join("workspace.json");
    std::fs::write(
        &workspace_path,
        br#"{"schemaVersion":1,"providers":[],"projects":[],"ideas":[],"custom":{"keep":true}}"#,
    )
    .unwrap();
    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        backend
            .update_settings(UpdateSettingsRequest {
                locale: "fr-FR".into(),
                safety_mode: "governed_developer".into(),
                default_runtime: "codex-cli".into(),
            })
            .unwrap_err()
            .code,
        "settings_invalid"
    );
    let settings = backend
        .update_settings(UpdateSettingsRequest {
            locale: "vi-VN".into(),
            safety_mode: "governed_developer".into(),
            default_runtime: "openai-compatible".into(),
        })
        .unwrap();
    assert_eq!(settings.locale, "vi-VN");
    assert_eq!(settings.default_runtime, "openai-compatible");
    drop(backend);

    let document: serde_json::Value =
        serde_json::from_slice(&std::fs::read(workspace_path).unwrap()).unwrap();
    assert_eq!(document["settings"]["locale"], "vi-VN");
    assert_eq!(document["settings"]["safetyMode"], "governed_developer");
    assert_eq!(document["settings"]["defaultRuntime"], "openai-compatible");
    assert_eq!(document["custom"]["keep"], true);
}

fn recovery_started_event() -> game_studio_backend::model::TaskEvent {
    game_studio_backend::model::TaskEvent::new(
        "task-recovery",
        "session-recovery",
        1,
        "2026-09-09T00:00:01Z",
        "codex-cli",
        game_studio_backend::model::TaskEventKind::TaskStarted,
    )
}

#[test]
fn recovery_rejects_invalid_runtime_without_rewriting_sources() {
    let data = tempfile::tempdir().unwrap();
    let mut snapshot = valid_recovery_snapshot();
    snapshot.runtime = "unknown-runtime".into();
    let sources = seed_recovery_session(&data, &snapshot, &[recovery_started_event()]);
    assert_recovery_rejected_without_mutation(&data, &sources);
}

#[test]
fn recovery_rejects_invalid_locale_without_rewriting_sources() {
    let data = tempfile::tempdir().unwrap();
    let mut snapshot = valid_recovery_snapshot();
    snapshot.locale = "fr-FR".into();
    let sources = seed_recovery_session(&data, &snapshot, &[recovery_started_event()]);
    assert_recovery_rejected_without_mutation(&data, &sources);
}

#[test]
fn recovery_rejects_invalid_message_role_without_rewriting_sources() {
    let data = tempfile::tempdir().unwrap();
    let mut snapshot = valid_recovery_snapshot();
    snapshot
        .messages
        .push(game_studio_backend::runtime::ProviderChatMessage {
            role: "system".into(),
            content: "not permitted in persisted session history".into(),
        });
    let sources = seed_recovery_session(&data, &snapshot, &[recovery_started_event()]);
    assert_recovery_rejected_without_mutation(&data, &sources);
}

#[test]
fn recovery_rejects_active_task_status_mismatch_without_rewriting_sources() {
    let data = tempfile::tempdir().unwrap();
    let mut snapshot = valid_recovery_snapshot();
    snapshot.active_task_id = None;
    let sources = seed_recovery_session(&data, &snapshot, &[recovery_started_event()]);
    assert_recovery_rejected_without_mutation(&data, &sources);
}

#[test]
fn recovery_rejects_non_monotonic_event_log_without_rewriting_sources() {
    let data = tempfile::tempdir().unwrap();
    let snapshot = valid_recovery_snapshot();
    let duplicate = game_studio_backend::model::TaskEvent::new(
        "task-recovery",
        "session-recovery",
        1,
        "2026-09-09T00:00:02Z",
        "codex-cli",
        game_studio_backend::model::TaskEventKind::AssistantDelta {
            text: "late".into(),
        },
    );
    let sources = seed_recovery_session(&data, &snapshot, &[recovery_started_event(), duplicate]);
    assert_recovery_rejected_without_mutation(&data, &sources);
}

#[test]
fn recovery_rejects_terminal_transition_directly_from_waiting_state() {
    use game_studio_backend::model::{TaskEvent, TaskEventKind};
    for waiting in [
        TaskEventKind::UserInputRequested {
            prompt: "input".into(),
        },
        TaskEventKind::ApprovalRequested {
            action: "write".into(),
            risk: "medium".into(),
            approval_id: None,
            call_id: None,
            tool_name: None,
            plan_digest: None,
            revision: None,
            expires_at: None,
            target_paths: None,
            preview: None,
        },
    ] {
        let data = tempfile::tempdir().unwrap();
        let snapshot = valid_recovery_snapshot();
        let events = vec![
            recovery_started_event(),
            TaskEvent::new(
                "task-recovery",
                "session-recovery",
                2,
                "now",
                "codex-cli",
                waiting,
            ),
            TaskEvent::new(
                "task-recovery",
                "session-recovery",
                3,
                "now",
                "codex-cli",
                TaskEventKind::TaskCompleted,
            ),
        ];
        let sources = seed_recovery_session(&data, &snapshot, &events);
        assert_recovery_rejected_without_mutation(&data, &sources);
    }
}

#[test]
fn recovery_accepts_waiting_resume_then_terminal_history() {
    use game_studio_backend::model::{TaskEvent, TaskEventKind, TaskStatus};
    let data = tempfile::tempdir().unwrap();
    let mut snapshot = valid_recovery_snapshot();
    snapshot.status = TaskStatus::Completed;
    let events = vec![
        recovery_started_event(),
        TaskEvent::new(
            "task-recovery",
            "session-recovery",
            2,
            "now",
            "codex-cli",
            TaskEventKind::UserInputRequested {
                prompt: "input".into(),
            },
        ),
        TaskEvent::new(
            "task-recovery",
            "session-recovery",
            3,
            "now",
            "codex-cli",
            TaskEventKind::TaskStarted,
        ),
        TaskEvent::new(
            "task-recovery",
            "session-recovery",
            4,
            "now",
            "codex-cli",
            TaskEventKind::TaskCompleted,
        ),
    ];
    seed_recovery_session(&data, &snapshot, &events);
    let backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        backend.list_sessions().unwrap()[0].status,
        TaskStatus::Completed
    );
}

#[test]
fn recovery_accepts_durable_approval_resolution_before_execution_resumes() {
    use game_studio_backend::model::{
        ApprovalEventResolution, TaskEvent, TaskEventKind, TaskStatus,
    };
    let data = tempfile::tempdir().unwrap();
    let mut snapshot = valid_recovery_snapshot();
    snapshot.status = TaskStatus::Completed;
    let events = vec![
        recovery_started_event(),
        TaskEvent::new(
            "task-recovery",
            "session-recovery",
            2,
            "now",
            "codex-cli",
            TaskEventKind::ApprovalRequested {
                action: "Read src/main.ts".into(),
                risk: "projectRead".into(),
                approval_id: Some("approval-1".into()),
                call_id: Some("call-1".into()),
                tool_name: Some("read_project_text".into()),
                plan_digest: Some("digest".into()),
                revision: Some(1),
                expires_at: Some("2026-09-09T00:05:00Z".into()),
                target_paths: Some(vec!["src/main.ts".into()]),
                preview: Some("src/main.ts · 256 bytes".into()),
            },
        ),
        TaskEvent::new(
            "task-recovery",
            "session-recovery",
            3,
            "now",
            "codex-cli",
            TaskEventKind::ApprovalResolved {
                approval_id: "approval-1".into(),
                resolution: ApprovalEventResolution::Approved,
            },
        ),
        TaskEvent::new(
            "task-recovery",
            "session-recovery",
            4,
            "now",
            "codex-cli",
            TaskEventKind::TaskCompleted,
        ),
    ];
    seed_recovery_session(&data, &snapshot, &events);
    let backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        backend.list_sessions().unwrap()[0].status,
        TaskStatus::Completed
    );
}

#[test]
fn recovery_replays_committed_events_over_stale_status_projection() {
    use game_studio_backend::{
        model::{SessionIndex, SessionMetadata, TaskEvent, TaskEventKind, TaskStatus},
        runtime::ProviderChatMessage,
        storage::Storage,
    };
    let data = tempfile::tempdir().unwrap();
    let mut snapshot = valid_recovery_snapshot();
    // Structurally valid, but stale relative to the committed terminal event.
    snapshot.status = TaskStatus::Running;
    snapshot.messages.push(ProviderChatMessage::user("first"));
    let storage = Storage::new(data.path());
    drop(GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap());
    storage.write_session_snapshot(&snapshot).unwrap();
    storage.write_session_results(&snapshot.id, &[]).unwrap();
    storage
        .write_session_index(&SessionIndex {
            schema_version: 2,
            sessions: vec![SessionMetadata {
                id: snapshot.id.clone(),
                created_at: snapshot.created_at.clone(),
                updated_at: "stale".into(),
                status: TaskStatus::Running,
            }],
        })
        .unwrap();
    storage
        .append_event(&TaskEvent::new(
            "task-recovery",
            "session-recovery",
            1,
            "2026-09-09T00:00:01Z",
            "codex-cli",
            TaskEventKind::TaskStarted,
        ))
        .unwrap();
    storage
        .append_event(&TaskEvent::new(
            "task-recovery",
            "session-recovery",
            2,
            "2026-09-09T00:00:02Z",
            "codex-cli",
            TaskEventKind::AssistantDelta {
                text: "answer".into(),
            },
        ))
        .unwrap();
    storage
        .append_event(&TaskEvent::new(
            "task-recovery",
            "session-recovery",
            3,
            "2026-09-09T00:00:03Z",
            "codex-cli",
            TaskEventKind::TaskCompleted,
        ))
        .unwrap();
    let backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let view = backend.list_sessions().unwrap().pop().unwrap();
    assert_eq!(view.status, TaskStatus::Completed);
    assert_eq!(
        view.messages
            .iter()
            .filter(|m| m.role == "assistant")
            .count(),
        1
    );
}

#[test]
fn recovery_marks_persisted_continuation_without_task_started_as_interrupted() {
    use game_studio_backend::model::{TaskEvent, TaskEventKind, TaskStatus};

    let data = tempfile::tempdir().unwrap();
    let mut snapshot = valid_recovery_snapshot();
    snapshot.status = TaskStatus::Queued;
    snapshot.active_task_id = Some("task-continuation".into());
    snapshot
        .messages
        .push(game_studio_backend::runtime::ProviderChatMessage::user(
            "next turn",
        ));
    let events = [
        recovery_started_event(),
        TaskEvent::new(
            "task-recovery",
            "session-recovery",
            2,
            "2026-09-09T00:00:02Z",
            "codex-cli",
            TaskEventKind::TaskCompleted,
        ),
    ];
    seed_recovery_session(&data, &snapshot, &events);

    let backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let recovered = backend.list_sessions().unwrap().pop().unwrap();
    assert_eq!(recovered.status, TaskStatus::Interrupted);
    assert_eq!(
        recovered.active_task_id.as_deref(),
        Some("task-continuation")
    );
    assert_eq!(recovered.messages.last().unwrap().content, "next turn");
    drop(backend);

    let reopened = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let durable = reopened.list_sessions().unwrap().pop().unwrap();
    assert_eq!(durable.status, TaskStatus::Interrupted);
    assert_eq!(durable.active_task_id.as_deref(), Some("task-continuation"));
}

#[test]
fn missing_event_file_is_distinct_from_unreadable_event_file() {
    use game_studio_backend::storage::Storage;
    let data = tempfile::tempdir().unwrap();
    let storage = Storage::new(data.path());
    assert_eq!(
        storage.read_events("session").unwrap_err().code,
        "state_missing"
    );
    std::fs::create_dir_all(data.path().join("sessions/session/events.jsonl")).unwrap();
    assert_eq!(
        storage.read_events("session").unwrap_err().code,
        "state_unreadable"
    );
}

#[test]
fn event_append_normalizes_unterminated_existing_log() {
    use game_studio_backend::{
        model::{TaskEvent, TaskEventKind},
        storage::Storage,
    };
    let data = tempfile::tempdir().unwrap();
    let storage = Storage::new(data.path());
    let path = data.path().join("sessions/s/events.jsonl");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let first = TaskEvent::new("t", "s", 1, "now", "codex-cli", TaskEventKind::TaskStarted);
    std::fs::write(&path, serde_json::to_vec(&first).unwrap()).unwrap();
    let second = TaskEvent::new(
        "t",
        "s",
        2,
        "now",
        "codex-cli",
        TaskEventKind::TaskCompleted,
    );
    storage.append_event(&second).unwrap();
    let events = storage.read_events("s").unwrap();
    assert_eq!(events, vec![first, second]);
}

#[test]
fn queue_bundle_rolls_back_after_snapshot_results_or_index_failure() {
    for target in ["snapshot.json", "results.json", "index.json"] {
        let data = tempfile::tempdir().unwrap();
        let (mut backend, session) = registered_session(&data);
        let target_path = if target == "index.json" {
            data.path().join("sessions/index.json")
        } else {
            data.path().join("sessions").join(&session.id).join(target)
        };
        let snapshot_before = std::fs::read(
            data.path()
                .join("sessions")
                .join(&session.id)
                .join("snapshot.json"),
        )
        .unwrap();
        let results_before = std::fs::read(
            data.path()
                .join("sessions")
                .join(&session.id)
                .join("results.json"),
        )
        .unwrap();
        let index_before = std::fs::read(data.path().join("sessions/index.json")).unwrap();
        std::fs::remove_file(&target_path).unwrap();
        std::fs::create_dir(&target_path).unwrap();
        assert!(backend.start_task(task_request(&session.id, None)).is_err());
        assert_eq!(
            backend.list_sessions().unwrap()[0].status,
            game_studio_backend::model::TaskStatus::Idle
        );
        // Remove the injected failure and verify every prior projection was
        // restored byte-for-byte before restart.
        std::fs::remove_dir(&target_path).unwrap();
        std::fs::write(
            data.path()
                .join("sessions")
                .join(&session.id)
                .join("snapshot.json"),
            &snapshot_before,
        )
        .unwrap();
        std::fs::write(
            data.path()
                .join("sessions")
                .join(&session.id)
                .join("results.json"),
            &results_before,
        )
        .unwrap();
        std::fs::write(data.path().join("sessions/index.json"), &index_before).unwrap();
        assert_eq!(
            std::fs::read(data.path().join("sessions/index.json")).unwrap(),
            index_before
        );
        drop(backend);
        GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    }
}

#[test]
fn migrated_workspace_reopens_and_legacy_updates_preserve_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace.json");
    std::fs::write(
        &path,
        br#"{"schemaVersion":1,"providers":[],"projects":[],"ideas":[],"custom":{"keep":true}}"#,
    )
    .unwrap();
    let mut backend = GameStudioBackend::open(dir.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        backend.load_workspace().unwrap().workspace.schema_version,
        2
    );
    backend
        .add_idea(IdeaInput {
            title: "Keep".into(),
            description: "A brief".into(),
        })
        .unwrap();
    drop(backend);
    let reopened = GameStudioBackend::open(dir.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(reopened.load_workspace().unwrap().workspace.ideas.len(), 1);
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(value["settings"]["locale"], "en-US");
    assert_eq!(value["custom"]["keep"], true);
    assert_eq!(
        reopened.list_skill_catalog().unwrap_err().code,
        "skill_catalog_unavailable"
    );
}

#[test]
fn ipc_requests_reject_unknown_fields_and_snake_case() {
    assert!(
        serde_json::from_str::<SessionRequest>(r#"{"sessionId":"s","path":"secret"}"#).is_err()
    );
    assert!(serde_json::from_str::<SessionRequest>(r#"{"session_id":"s"}"#).is_err());
    let request: SessionRequest = serde_json::from_str(r#"{"sessionId":"s"}"#).unwrap();
    assert_eq!(request.session_id, "s");
    assert!(serde_json::from_str::<CreateSessionRequest>(
        r#"{"projectId":"p","title":"T","runtime":"hermes","locale":"en-US","command":"unsafe"}"#
    )
    .is_err());
    assert!(serde_json::from_str::<RespondToolApprovalRequest>(
        r#"{"approvalId":"a","taskId":"t","sessionId":"s","projectId":"p","planDigest":"d","revision":1,"choice":"approve","extra":true}"#
    )
    .is_err());
    assert!(serde_json::from_str::<RespondToolApprovalRequest>(
        r#"{"approvalId":"a","taskId":"t","sessionId":"s","projectId":"p","planDigest":"d","revision":1,"choice":"approve"}"#
    )
    .is_ok());
}

#[test]
fn openai_backend_runs_a_fake_provider_round_through_approval_and_tool_result() {
    use game_studio_backend::model::{TaskEvent, TaskEventKind, TaskStatus};
    use game_studio_backend::state::ProviderInput;

    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    std::fs::create_dir_all(project.join("Assets")).unwrap();
    std::fs::create_dir_all(project.join("ProjectSettings")).unwrap();
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(
        project.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1",
    )
    .unwrap();
    std::fs::write(project.join("src/main.ts"), "export const answer = 42;\n").unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&project)
        .status()
        .unwrap()
        .success());

    let (port, server) = fake_provider_server(vec![
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call-1\",\"type\":\"function\",\"function\":{\"name\":\"read_project_text\",\"arguments\":\"{\\\"path\\\":\\\"src/main.ts\\\"}\"}}]}}]}\n",
                "data: [DONE]\n"
            )
            .to_string(),
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Read complete.\"}}]}\n",
                "data: [DONE]\n"
            )
            .to_string(),
        ]);

    let events = Arc::new(Mutex::new(Vec::<TaskEvent>::new()));
    let sink_events = events.clone();
    let mut backend = GameStudioBackend::open(
        data.path(),
        Arc::new(move |event| sink_events.lock().unwrap().push(event)),
    )
    .unwrap();
    let registered = backend
        .register_project(game_studio_backend::backend::RegisterProjectRequest {
            path: project.display().to_string(),
        })
        .unwrap();
    let provider = backend
        .save_provider(ProviderInput {
            name: "Fake".into(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
            model: "fake-model".into(),
            protocol: "openai-compatible".into(),
        })
        .unwrap();
    let session = backend
        .create_session(game_studio_backend::backend::CreateSessionRequest {
            project_id: registered.id,
            title: "Broker E2E".into(),
            runtime: "openai-compatible".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let started = backend
        .start_task(game_studio_backend::backend::StartTaskRequest {
            session_id: session.id.clone(),
            prompt: "Inspect src/main.ts".into(),
            model: None,
            provider_id: Some(provider.id),
            credential: None,
            skill_ids: None,
        })
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    let approval = loop {
        if let Some(approval) = events
            .lock()
            .unwrap()
            .iter()
            .find_map(|event| match &event.kind {
                TaskEventKind::ApprovalRequested {
                    approval_id: Some(approval_id),
                    plan_digest: Some(plan_digest),
                    revision: Some(revision),
                    ..
                } => Some((approval_id.clone(), plan_digest.clone(), *revision)),
                _ => None,
            })
        {
            break approval;
        }
        assert!(
            Instant::now() < deadline,
            "fake provider did not request approval"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    backend
        .respond_tool_approval(RespondToolApprovalRequest {
            approval_id: approval.0,
            task_id: started.task_id.clone(),
            session_id: session.id.clone(),
            project_id: session.project_id.clone(),
            plan_digest: approval.1,
            revision: approval.2,
            choice: "approve".into(),
        })
        .unwrap();

    loop {
        if events.lock().unwrap().iter().any(|event| {
            event.task_id == started.task_id && matches!(event.kind, TaskEventKind::TaskCompleted)
        }) {
            break;
        }
        assert!(Instant::now() < deadline, "fake provider did not complete");
        std::thread::sleep(Duration::from_millis(10));
    }
    server.join().unwrap();
    let events = events.lock().unwrap();
    let sequences = events
        .iter()
        .filter(|event| event.task_id == started.task_id)
        .map(|event| event.sequence)
        .collect::<Vec<_>>();
    assert!(sequences.windows(2).all(|window| window[1] > window[0]));
    assert!(events.iter().any(|event| matches!(
        event.kind,
        TaskEventKind::ApprovalResolved {
            resolution: game_studio_backend::model::ApprovalEventResolution::Approved,
            ..
        }
    )));
    assert_eq!(
        backend.list_sessions().unwrap()[0].status,
        TaskStatus::Completed
    );
}

#[test]
fn approved_read_is_rejected_if_the_file_changes_after_approval_is_requested() {
    use game_studio_backend::model::TaskEventKind;

    let (port, server) = fake_provider_server(vec![
        provider_tool_call_body(
            "read-drift",
            "read_project_text",
            serde_json::json!({"path": "src/main.ts"}),
        ),
        provider_final_body("Read result handled."),
    ]);
    let mut fixture = FacadeFixture::new(port);
    let target = fixture.project.join("src/main.ts");
    std::fs::write(&target, "approved preimage\n").unwrap();

    let started = fixture.start("Read the source file");
    let approval = wait_for_approval(&fixture.events, &started.task_id);
    std::fs::write(&target, "changed after approval request\n").unwrap();
    respond_to_approval(&fixture, &started, approval, "approve");
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    let events = assert_normalized_durable_events(&fixture, &started.task_id);
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        TaskEventKind::ToolFinished {
            status,
            tool_name: Some(tool_name),
            summary: Some(summary),
            ..
        } if status == "failed"
            && tool_name == "read_project_text"
            && summary.contains("changed")
    )));
    assert!(fixture
        .tool_receipts(&started.task_id)
        .iter()
        .any(|receipt| receipt["resultCode"] == "tool_target_drift"));
}

#[test]
fn openai_facade_auto_allows_bounded_project_listing() {
    use game_studio_backend::model::{TaskEventKind, TaskStatus};

    let (port, server) = fake_provider_server(vec![
        provider_tool_call_body(
            "list-1",
            "list_project_files",
            serde_json::json!({"prefix": "src", "depth": 1}),
        ),
        provider_final_body("Listing complete."),
    ]);
    let mut fixture = FacadeFixture::new(port);
    std::fs::write(
        fixture.project.join("src/main.ts"),
        "export const value = 1;\n",
    )
    .unwrap();

    let started = fixture.start("List the source files");
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    let events = assert_normalized_durable_events(&fixture, &started.task_id);
    assert!(!events
        .iter()
        .any(|event| matches!(event.kind, TaskEventKind::ApprovalRequested { .. })));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        TaskEventKind::ToolFinished {
            status,
            tool_name: Some(tool_name),
            ..
        } if status == "success" && tool_name == "list_project_files"
    )));
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCompleted
    ));
    assert_eq!(
        fixture.backend.list_sessions().unwrap()[0].status,
        TaskStatus::Completed
    );

    let receipts = fixture.tool_receipts(&started.task_id);
    assert_eq!(
        receipts
            .iter()
            .map(|receipt| receipt["resultCode"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["prepared", "success"]
    );
    assert!(receipts.iter().all(|receipt| {
        receipt["tool"] == "list_project_files"
            && receipt["actor"] == "policy"
            && receipt["decision"] == "auto_allowed"
            && receipt.get("summary").is_none()
    }));
}

#[test]
fn openai_facade_denied_write_preserves_the_file() {
    use game_studio_backend::model::{ApprovalEventResolution, TaskEventKind};

    let original = "export const value = 1;\n";
    let replacement = "export const value = 2;\n";
    let (port, server) = fake_provider_server(vec![
        provider_tool_call_body(
            "write-denied",
            "write_project_text",
            serde_json::json!({
                "path": "src/main.ts",
                "content": replacement,
                "expectedSha256": format!("{:x}", sha2::Sha256::digest(original.as_bytes())),
            }),
        ),
        provider_final_body("Write was not performed."),
    ]);
    let mut fixture = FacadeFixture::new(port);
    std::fs::write(fixture.project.join("src/main.ts"), original).unwrap();

    let started = fixture.start("Try to update src/main.ts");
    let approval = wait_for_approval(&fixture.events, &started.task_id);
    respond_to_approval(&fixture, &started, approval, "deny");
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    assert_eq!(
        std::fs::read_to_string(fixture.project.join("src/main.ts")).unwrap(),
        original
    );
    let events = assert_normalized_durable_events(&fixture, &started.task_id);
    assert!(events.iter().any(|event| matches!(
        event.kind,
        TaskEventKind::ApprovalResolved {
            resolution: ApprovalEventResolution::Denied,
            ..
        }
    )));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        TaskEventKind::ToolFinished {
            status,
            tool_name: Some(tool_name),
            ..
        } if status == "denied" && tool_name == "write_project_text"
    )));

    let receipts = fixture.tool_receipts(&started.task_id);
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["tool"], "write_project_text");
    assert_eq!(receipts[0]["path"], "src/main.ts");
    assert_eq!(receipts[0]["decision"], "denied");
    assert_eq!(receipts[0]["actor"], "user");
    assert_eq!(receipts[0]["resultCode"], "approval_denied");
}

#[test]
fn openai_facade_approved_write_uses_the_sha256_guard() {
    use game_studio_backend::model::{ApprovalEventResolution, TaskEventKind};

    let original = "export const value = 1;\n";
    let replacement = "export const value = 2;\n";
    let expected_sha256 = format!("{:x}", sha2::Sha256::digest(original.as_bytes()));
    let (port, server) = fake_provider_server(vec![
        provider_tool_call_body(
            "write-approved",
            "write_project_text",
            serde_json::json!({
                "path": "src/main.ts",
                "content": replacement,
                "expectedSha256": expected_sha256,
            }),
        ),
        provider_final_body("Write complete."),
    ]);
    let mut fixture = FacadeFixture::new(port);
    std::fs::write(fixture.project.join("src/main.ts"), original).unwrap();

    let started = fixture.start("Update src/main.ts with its current hash");
    let approval = wait_for_approval(&fixture.events, &started.task_id);
    respond_to_approval(&fixture, &started, approval, "approve");
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    assert_eq!(
        std::fs::read_to_string(fixture.project.join("src/main.ts")).unwrap(),
        replacement
    );
    let events = assert_normalized_durable_events(&fixture, &started.task_id);
    assert!(events.iter().any(|event| matches!(
        event.kind,
        TaskEventKind::ApprovalResolved {
            resolution: ApprovalEventResolution::Approved,
            ..
        }
    )));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        TaskEventKind::ToolStarted {
            tool_name: Some(tool_name),
            arguments_summary: Some(summary),
            ..
        } if tool_name == "write_project_text" && summary.contains(&expected_sha256)
    )));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        TaskEventKind::ToolFinished {
            status,
            tool_name: Some(tool_name),
            ..
        } if status == "success" && tool_name == "write_project_text"
    )));
    let receipts = fixture.tool_receipts(&started.task_id);
    assert_eq!(receipts.len(), 2);
    assert_eq!(
        receipts
            .iter()
            .map(|receipt| receipt["resultCode"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["prepared", "success"]
    );
    let serialized = serde_json::to_string(&receipts).unwrap();
    assert!(!serialized.contains(original));
    assert!(!serialized.contains(replacement));
}

#[test]
fn openai_facade_approved_check_emits_broker_command_evidence() {
    use game_studio_backend::model::{CommandResultSource, TaskEventKind};

    let (port, server) = fake_provider_server(vec![
        provider_tool_call_body(
            "check-approved",
            "run_project_check",
            serde_json::json!({"checkId": "git_status"}),
        ),
        provider_final_body("Check complete."),
    ]);
    let mut fixture = FacadeFixture::new(port);

    let started = fixture.start("Run the bounded git status check");
    let approval = wait_for_approval(&fixture.events, &started.task_id);
    respond_to_approval(&fixture, &started, approval, "approve");
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    let events = assert_normalized_durable_events(&fixture, &started.task_id);
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        TaskEventKind::CommandResult {
            command,
            exit_code: 0,
            source: Some(CommandResultSource::Broker),
            ..
        } if command.contains("git_status")
    )));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        TaskEventKind::ToolFinished {
            status,
            tool_name: Some(tool_name),
            ..
        } if status == "success" && tool_name == "run_project_check"
    )));

    let receipts = fixture.tool_receipts(&started.task_id);
    assert_eq!(
        receipts
            .iter()
            .map(|receipt| receipt["resultCode"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["prepared", "success"]
    );
    let terminal = receipts.last().unwrap();
    assert_eq!(terminal["tool"], "run_project_check");
    assert_eq!(terminal["checkId"], "git_status");
    assert_eq!(terminal["decision"], "approved");
    assert_eq!(terminal["actor"], "user");
    assert_eq!(terminal["exitCode"], 0);
    assert!(terminal["durationMs"].as_u64().is_some());
    assert_eq!(terminal["timedOut"], false);
    assert_eq!(terminal["cancelled"], false);
    assert!(terminal["truncated"].is_boolean());
    assert!(terminal.get("summary").is_none());
}

#[test]
fn openai_packet_path_writes_scoped_fixture_and_verifies_from_real_check() {
    use game_studio_backend::model::{CommandResultSource, TaskEventKind};

    let original = "def reward(level):\n    return max(0, level - 1) * 10\n";
    let replacement = "def reward(level):\n    return max(0, level) * 10\n";
    let expected_sha256 = format!("{:x}", sha2::Sha256::digest(original.as_bytes()));
    let (port, server) = fake_provider_server(vec![
        provider_tool_call_body(
            "packet-write",
            "write_project_text",
            serde_json::json!({
                "path": "reward.py",
                "content": replacement,
                "expectedSha256": expected_sha256,
            }),
        ),
        provider_tool_call_body(
            "packet-check",
            "run_project_check",
            serde_json::json!({"checkId": "python_unittest"}),
        ),
        provider_final_body("Packet complete."),
    ]);
    let mut fixture = FacadeFixture::new(port);
    std::fs::create_dir_all(fixture.project.join("tests")).unwrap();
    std::fs::write(fixture.project.join("reward.py"), original).unwrap();
    std::fs::write(
        fixture.project.join("tests/test_reward.py"),
        "import unittest\nfrom reward import reward\n\nclass RewardTests(unittest.TestCase):\n    def test_level_three(self): self.assertEqual(reward(3), 30)\n    def test_zero(self): self.assertEqual(reward(0), 0)\n",
    )
    .unwrap();

    let packet = fixture
        .backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            title: "Fix reward".into(),
            prompt: "Fix reward and run the acceptance check.".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "openai-compatible".into(),
        })
        .unwrap();
    let started = fixture
        .backend
        .start_work_packet(StartWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            packet_id: packet.id.clone(),
            expected_revision: packet.revision,
            session_id: fixture.session.id.clone(),
            model: None,
            provider_id: Some(fixture.provider_id.clone()),
            credential: None,
            skill_ids: None,
        })
        .unwrap();

    let first_approval = wait_for_approval(&fixture.events, &started.task_id);
    respond_to_approval(&fixture, &started, first_approval, "approve");
    let second_approval = wait_for_approval_count(&fixture.events, &started.task_id, 2);
    respond_to_approval(&fixture, &started, second_approval, "approve");
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    let events = assert_normalized_durable_events(&fixture, &started.task_id);
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        TaskEventKind::CommandResult {
            command,
            exit_code: 0,
            source: Some(CommandResultSource::Broker),
            ..
        } if command.contains("python_unittest")
    )));
    assert_eq!(
        std::fs::read_to_string(fixture.project.join("reward.py")).unwrap(),
        replacement
    );
    let verified = fixture
        .backend
        .get_work_packet(WorkPacketRequest {
            project_id: fixture.session.project_id,
            packet_id: packet.id,
        })
        .unwrap();
    assert_eq!(
        verified.status,
        game_studio_backend::work_packet::PacketStatus::Verified
    );
    assert_eq!(verified.evidence.len(), 1);
    assert_eq!(verified.evidence[0].exit_code, 0);
}

#[test]
fn openai_packet_check_becomes_stale_when_scope_changes_before_terminal() {
    let original = "def reward(level):\n    return max(0, level - 1) * 10\n";
    let replacement = "def reward(level):\n    return max(0, level) * 10\n";
    let changed_after_check = "def reward(level):\n    return max(0, level + 1) * 10\n";
    let expected_sha256 = format!("{:x}", sha2::Sha256::digest(original.as_bytes()));
    let (port, server) = fake_provider_server(vec![
        provider_tool_call_body(
            "packet-write-stale",
            "write_project_text",
            serde_json::json!({
                "path": "reward.py",
                "content": replacement,
                "expectedSha256": expected_sha256,
            }),
        ),
        provider_tool_call_body(
            "packet-check-stale",
            "run_project_check",
            serde_json::json!({"checkId": "python_unittest"}),
        ),
        provider_final_body("Packet complete but changed after check."),
    ]);
    let mut fixture = FacadeFixture::new(port);
    std::fs::create_dir_all(fixture.project.join("tests")).unwrap();
    std::fs::write(fixture.project.join("reward.py"), original).unwrap();
    std::fs::write(
        fixture.project.join("tests/test_reward.py"),
        "import unittest\nfrom reward import reward\n\nclass RewardTests(unittest.TestCase):\n    def test_level_three(self): self.assertEqual(reward(3), 30)\n    def test_zero(self): self.assertEqual(reward(0), 0)\n",
    )
    .unwrap();
    let packet = fixture
        .backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            title: "Fix reward".into(),
            prompt: "Fix reward and run the acceptance check.".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "openai-compatible".into(),
        })
        .unwrap();
    let started = fixture
        .backend
        .start_work_packet(StartWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            packet_id: packet.id.clone(),
            expected_revision: packet.revision,
            session_id: fixture.session.id.clone(),
            model: None,
            provider_id: Some(fixture.provider_id.clone()),
            credential: None,
            skill_ids: None,
        })
        .unwrap();
    let events = fixture.events.clone();
    let target = fixture.project.join("reward.py");
    let mutation = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let observed = events.lock().unwrap().iter().any(|event| {
                matches!(&event.kind, game_studio_backend::model::TaskEventKind::CommandResult { command, .. } if command.contains("python_unittest"))
            });
            if observed {
                std::fs::write(&target, changed_after_check).unwrap();
                return;
            }
            assert!(Instant::now() < deadline, "packet check did not run");
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    respond_to_approval(
        &fixture,
        &started,
        wait_for_approval(&fixture.events, &started.task_id),
        "approve",
    );
    respond_to_approval(
        &fixture,
        &started,
        wait_for_approval_count(&fixture.events, &started.task_id, 2),
        "approve",
    );
    wait_for_terminal(&fixture.events, &started.task_id);
    mutation.join().unwrap();
    server.join().unwrap();

    let stale = fixture
        .backend
        .get_work_packet(WorkPacketRequest {
            project_id: fixture.session.project_id,
            packet_id: packet.id,
        })
        .unwrap();
    assert_eq!(
        stale.status,
        game_studio_backend::work_packet::PacketStatus::Completed
    );
    assert_eq!(stale.reason_code, "checks_stale");
    assert_eq!(stale.evidence.len(), 1);
}

#[test]
fn openai_packet_denial_preserves_file_and_fails_with_specific_reason() {
    let original = "def reward(level): return 20\n";
    let (port, server) = fake_provider_server(vec![
        provider_tool_call_body(
            "packet-denied",
            "write_project_text",
            serde_json::json!({
                "path": "reward.py",
                "content": "def reward(level): return 30\n",
                "expectedSha256": format!("{:x}", sha2::Sha256::digest(original.as_bytes())),
            }),
        ),
        provider_final_body("Denied write handled."),
    ]);
    let mut fixture = FacadeFixture::new(port);
    std::fs::write(fixture.project.join("reward.py"), original).unwrap();
    let packet = fixture
        .backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            title: "Fix reward".into(),
            prompt: "Fix reward.".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "openai-compatible".into(),
        })
        .unwrap();
    let started = fixture
        .backend
        .start_work_packet(StartWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            packet_id: packet.id.clone(),
            expected_revision: packet.revision,
            session_id: fixture.session.id.clone(),
            model: None,
            provider_id: Some(fixture.provider_id.clone()),
            credential: None,
            skill_ids: None,
        })
        .unwrap();
    respond_to_approval(
        &fixture,
        &started,
        wait_for_approval(&fixture.events, &started.task_id),
        "deny",
    );
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    assert_eq!(
        std::fs::read_to_string(fixture.project.join("reward.py")).unwrap(),
        original
    );
    let failed = fixture
        .backend
        .get_work_packet(WorkPacketRequest {
            project_id: fixture.session.project_id,
            packet_id: packet.id,
        })
        .unwrap();
    assert_eq!(
        failed.status,
        game_studio_backend::work_packet::PacketStatus::Failed
    );
    assert_eq!(failed.reason_code, "approval_denied");
}

#[test]
fn openai_packet_cancel_while_waiting_preserves_file_and_cancels_packet() {
    let original = "def reward(level): return 20\n";
    let (port, server) = fake_provider_server(vec![provider_tool_call_body(
        "packet-cancelled",
        "write_project_text",
        serde_json::json!({
            "path": "reward.py",
            "content": "def reward(level): return 30\n",
            "expectedSha256": format!("{:x}", sha2::Sha256::digest(original.as_bytes())),
        }),
    )]);
    let mut fixture = FacadeFixture::new(port);
    std::fs::write(fixture.project.join("reward.py"), original).unwrap();
    let packet = fixture
        .backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            title: "Fix reward".into(),
            prompt: "Fix reward.".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "openai-compatible".into(),
        })
        .unwrap();
    let started = fixture
        .backend
        .start_work_packet(StartWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            packet_id: packet.id.clone(),
            expected_revision: packet.revision,
            session_id: fixture.session.id.clone(),
            model: None,
            provider_id: Some(fixture.provider_id.clone()),
            credential: None,
            skill_ids: None,
        })
        .unwrap();
    let _ = wait_for_approval(&fixture.events, &started.task_id);
    fixture
        .backend
        .cancel_task(CancelTaskRequest {
            task_id: started.task_id.clone(),
        })
        .unwrap();
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    assert_eq!(
        std::fs::read_to_string(fixture.project.join("reward.py")).unwrap(),
        original
    );
    let cancelled = fixture
        .backend
        .get_work_packet(WorkPacketRequest {
            project_id: fixture.session.project_id,
            packet_id: packet.id,
        })
        .unwrap();
    assert_eq!(
        cancelled.status,
        game_studio_backend::work_packet::PacketStatus::Cancelled
    );
    assert_eq!(cancelled.reason_code, "cancelled");
    assert_eq!(
        fixture.backend.list_sessions().unwrap()[0].status,
        TaskStatus::Cancelled
    );
}

#[test]
fn openai_packet_cancel_stops_provider_follow_up_round_and_persists_one_terminal() {
    use game_studio_backend::model::{TaskEventKind, TaskStatus};

    let original = "def reward(level): return 20\n";
    let tool_call = |id: &str| {
        provider_tool_call_body(
            id,
            "write_project_text",
            serde_json::json!({
                "path": "reward.py",
                "content": "def reward(level): return 30\n",
                "expectedSha256": format!("{:x}", sha2::Sha256::digest(original.as_bytes())),
            }),
        )
    };
    let request_count = Arc::new(AtomicUsize::new(0));
    let (port, server) = counting_provider_server(
        vec![tool_call("cancel-first"), tool_call("cancel-follow-up")],
        request_count.clone(),
    );
    let mut fixture = FacadeFixture::new(port);
    std::fs::write(fixture.project.join("reward.py"), original).unwrap();
    let packet = fixture
        .backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            title: "Fix reward".into(),
            prompt: "Fix reward.".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "openai-compatible".into(),
        })
        .unwrap();
    let started = fixture
        .backend
        .start_work_packet(StartWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            packet_id: packet.id.clone(),
            expected_revision: packet.revision,
            session_id: fixture.session.id.clone(),
            model: None,
            provider_id: Some(fixture.provider_id.clone()),
            credential: None,
            skill_ids: None,
        })
        .unwrap();
    let _ = wait_for_approval(&fixture.events, &started.task_id);
    fixture
        .backend
        .cancel_task(CancelTaskRequest {
            task_id: started.task_id.clone(),
        })
        .unwrap();
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    assert_eq!(request_count.load(Ordering::SeqCst), 1);
    assert_eq!(
        std::fs::read_to_string(fixture.project.join("reward.py")).unwrap(),
        original
    );
    let durable = assert_normalized_durable_events(&fixture, &started.task_id);
    assert_eq!(
        durable
            .iter()
            .filter(|event| matches!(
                event.kind,
                TaskEventKind::TaskCompleted
                    | TaskEventKind::TaskFailed { .. }
                    | TaskEventKind::TaskCancelled
            ))
            .count(),
        1
    );
    assert!(matches!(
        durable.last().unwrap().kind,
        TaskEventKind::TaskCancelled
    ));
    assert_eq!(
        fixture.backend.list_sessions().unwrap()[0].status,
        TaskStatus::Cancelled
    );
    let cancelled = fixture
        .backend
        .get_work_packet(WorkPacketRequest {
            project_id: fixture.session.project_id,
            packet_id: packet.id,
        })
        .unwrap();
    assert_eq!(
        cancelled.status,
        game_studio_backend::work_packet::PacketStatus::Cancelled
    );
    assert_eq!(cancelled.reason_code, "cancelled");
}

#[test]
fn openai_packet_failed_check_can_repair_in_a_new_attempt_and_verify() {
    let original = "def reward(level):\n    return max(0, level - 1) * 10\n";
    let replacement = "def reward(level):\n    return max(0, level) * 10\n";
    let (port, server) = fake_provider_server(vec![
        provider_tool_call_body(
            "packet-check-red",
            "run_project_check",
            serde_json::json!({"checkId": "python_unittest"}),
        ),
        provider_final_body("The acceptance check failed."),
        provider_tool_call_body(
            "packet-repair",
            "write_project_text",
            serde_json::json!({
                "path": "reward.py",
                "content": replacement,
                "expectedSha256": format!("{:x}", sha2::Sha256::digest(original.as_bytes())),
            }),
        ),
        provider_tool_call_body(
            "packet-check-green",
            "run_project_check",
            serde_json::json!({"checkId": "python_unittest"}),
        ),
        provider_final_body("The repair passed its acceptance check."),
    ]);
    let mut fixture = FacadeFixture::new(port);
    std::fs::create_dir_all(fixture.project.join("tests")).unwrap();
    std::fs::write(fixture.project.join("reward.py"), original).unwrap();
    std::fs::write(
        fixture.project.join("tests/test_reward.py"),
        "import unittest\nfrom reward import reward\n\nclass RewardTests(unittest.TestCase):\n    def test_level_three(self): self.assertEqual(reward(3), 30)\n    def test_zero(self): self.assertEqual(reward(0), 0)\n",
    )
    .unwrap();
    let packet = fixture
        .backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            title: "Fix reward".into(),
            prompt: "Repair reward and prove it with the acceptance check.".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "openai-compatible".into(),
        })
        .unwrap();
    let first = fixture
        .backend
        .start_work_packet(StartWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            packet_id: packet.id.clone(),
            expected_revision: packet.revision,
            session_id: fixture.session.id.clone(),
            model: None,
            provider_id: Some(fixture.provider_id.clone()),
            credential: None,
            skill_ids: None,
        })
        .unwrap();
    respond_to_approval(
        &fixture,
        &first,
        wait_for_approval(&fixture.events, &first.task_id),
        "approve",
    );
    wait_for_terminal(&fixture.events, &first.task_id);
    let failed = fixture
        .backend
        .get_work_packet(WorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            packet_id: packet.id.clone(),
        })
        .unwrap();
    assert_eq!(
        failed.status,
        game_studio_backend::work_packet::PacketStatus::Failed
    );
    assert_eq!(failed.reason_code, "check_failed");

    fixture.session = fixture
        .backend
        .create_session(CreateSessionRequest {
            project_id: fixture.session.project_id.clone(),
            title: "Fix reward retry".into(),
            runtime: "openai-compatible".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let retry = fixture
        .backend
        .retry_work_packet(StartWorkPacketRequest {
            project_id: fixture.session.project_id.clone(),
            packet_id: packet.id.clone(),
            expected_revision: failed.revision,
            session_id: fixture.session.id.clone(),
            model: None,
            provider_id: Some(fixture.provider_id.clone()),
            credential: None,
            skill_ids: None,
        })
        .unwrap();
    respond_to_approval(
        &fixture,
        &retry,
        wait_for_approval(&fixture.events, &retry.task_id),
        "approve",
    );
    respond_to_approval(
        &fixture,
        &retry,
        wait_for_approval_count(&fixture.events, &retry.task_id, 2),
        "approve",
    );
    wait_for_terminal(&fixture.events, &retry.task_id);
    server.join().unwrap();

    assert_eq!(
        std::fs::read_to_string(fixture.project.join("reward.py")).unwrap(),
        replacement
    );
    let verified = fixture
        .backend
        .get_work_packet(WorkPacketRequest {
            project_id: fixture.session.project_id,
            packet_id: packet.id,
        })
        .unwrap();
    assert_eq!(
        verified.status,
        game_studio_backend::work_packet::PacketStatus::Verified
    );
    assert_eq!(verified.reason_code, "checks_verified");
    assert_eq!(verified.attempts, 2);
}

#[test]
fn openai_facade_cancellation_closes_a_pending_approval() {
    use game_studio_backend::model::{TaskEventKind, TaskStatus};

    let (port, server) = fake_provider_server(vec![provider_tool_call_body(
        "write-cancelled",
        "write_project_text",
        serde_json::json!({
            "path": "src/cancelled.ts",
            "content": "not written\n",
            "createOnly": true,
        }),
    )]);
    let mut fixture = FacadeFixture::new(port);

    let started = fixture.start("Request a write, then cancel");
    let approval = wait_for_approval(&fixture.events, &started.task_id);
    fixture
        .backend
        .cancel_task(CancelTaskRequest {
            task_id: started.task_id.clone(),
        })
        .unwrap();
    assert_eq!(
        fixture
            .backend
            .respond_tool_approval(RespondToolApprovalRequest {
                approval_id: approval.0,
                task_id: started.task_id.clone(),
                session_id: fixture.session.id.clone(),
                project_id: fixture.session.project_id.clone(),
                plan_digest: approval.1,
                revision: approval.2,
                choice: "approve".into(),
            })
            .unwrap_err()
            .code,
        "task_cancelled"
    );
    wait_for_terminal(&fixture.events, &started.task_id);
    server.join().unwrap();

    assert!(!fixture.project.join("src/cancelled.ts").exists());
    let events = assert_normalized_durable_events(&fixture, &started.task_id);
    assert!(matches!(
        events.last().unwrap().kind,
        TaskEventKind::TaskCancelled
    ));
    assert!(!events.iter().any(|event| matches!(
        event.kind,
        TaskEventKind::ApprovalResolved { .. } | TaskEventKind::ToolStarted { .. }
    )));
    assert_eq!(
        fixture.backend.list_sessions().unwrap()[0].status,
        TaskStatus::Cancelled
    );

    let receipts = fixture.tool_receipts(&started.task_id);
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["tool"], "write_project_text");
    assert_eq!(receipts[0]["path"], "src/cancelled.ts");
    assert_eq!(receipts[0]["decision"], "cancelled");
    assert_eq!(receipts[0]["actor"], "system");
    assert_eq!(receipts[0]["resultCode"], "task_cancelled");
}

#[test]
fn corrupt_workspace_is_preserved_and_missing_session_is_not_empty_success() {
    let dir = tempfile::tempdir().unwrap();
    let mut backend = GameStudioBackend::open(dir.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        backend
            .get_session_results(SessionRequest {
                session_id: "missing".into()
            })
            .unwrap_err()
            .code,
        "session_not_found"
    );
    assert!(backend
        .create_session(CreateSessionRequest {
            project_id: "missing".into(),
            title: "T".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into()
        })
        .is_err());
    drop(backend);
    std::fs::write(dir.path().join("workspace.json"), b"broken").unwrap();
    assert!(GameStudioBackend::open(dir.path(), Arc::new(|_| {})).is_err());
    assert_eq!(
        std::fs::read(dir.path().join("workspace.json")).unwrap(),
        b"broken"
    );
}

#[test]
fn command_result_payload_fields_match_frontend_camel_case() {
    let value = serde_json::to_value(game_studio_backend::model::TaskEventKind::CommandResult {
        command: "check".into(),
        exit_code: 7,
        artifact_path: None,
        artifact_sha256: None,
        duration_ms: None,
        summary: None,
        truncated: None,
        source: None,
    })
    .unwrap();
    assert_eq!(value["exitCode"], 7);
    assert!(value.get("exit_code").is_none());
}

#[test]
fn opening_invalid_v1_records_does_not_replace_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace.json");
    let source = br#"{"schemaVersion":1,"providers":"bad","projects":[],"ideas":[]}"#;
    std::fs::write(&path, source).unwrap();
    assert!(GameStudioBackend::open(dir.path(), Arc::new(|_| {})).is_err());
    assert_eq!(std::fs::read(path).unwrap(), source);
}

#[test]
fn recovered_running_sessions_are_interrupted_and_bounded_reads_fail_closed() {
    use game_studio_backend::{
        model::{SessionIndex, SessionMetadata, SessionSnapshot, TaskStatus},
        storage::Storage,
    };
    let dir = tempfile::tempdir().unwrap();
    drop(GameStudioBackend::open(dir.path(), Arc::new(|_| {})).unwrap());
    let storage = Storage::new(dir.path());
    let session = SessionSnapshot {
        schema_version: 2,
        id: "session-a".into(),
        project_id: "p".into(),
        title: "A".into(),
        runtime: "codex-cli".into(),
        locale: "en-US".into(),
        created_at: "now".into(),
        updated_at: "now".into(),
        status: TaskStatus::Running,
        active_task_id: Some("task-a".into()),
        thread_id: Some("thread-a".into()),
        revision: 1,
        pinned_at: None,
        unread: false,
        archived_at: None,
        forked_from_session_id: None,
        pending_fork_thread_id: None,
        messages: vec![],
    };
    storage.write_session_snapshot(&session).unwrap();
    storage.write_session_results(&session.id, &[]).unwrap();
    storage
        .append_event(&game_studio_backend::model::TaskEvent::new(
            "task-a",
            "session-a",
            1,
            "now",
            "codex-cli",
            game_studio_backend::model::TaskEventKind::TaskStarted,
        ))
        .unwrap();
    storage
        .write_session_index(&SessionIndex {
            schema_version: 2,
            sessions: vec![SessionMetadata {
                id: session.id.clone(),
                created_at: "now".into(),
                updated_at: "now".into(),
                status: TaskStatus::Running,
            }],
        })
        .unwrap();
    let backend = GameStudioBackend::open(dir.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        backend.list_sessions().unwrap()[0].status,
        TaskStatus::Interrupted
    );
    assert_eq!(
        storage.read_session_snapshot("session-a").unwrap().status,
        TaskStatus::Interrupted
    );
    assert_eq!(
        backend
            .get_session_changes(SessionRequest {
                session_id: "session-a".into()
            })
            .unwrap_err()
            .code,
        "baseline_unavailable"
    );
    assert!(storage.read_session_results("../escape").is_err());
    std::fs::write(
        dir.path().join("sessions/session-a/results.json"),
        vec![b' '; 32 * 1024 * 1024 + 1],
    )
    .unwrap();
    assert_eq!(
        storage.read_session_results("session-a").unwrap_err().code,
        "state_bounds"
    );
}

#[test]
fn eventless_queued_session_remains_recoverable_after_repeated_restarts() {
    use game_studio_backend::{
        model::{SessionIndex, SessionMetadata, SessionSnapshot, TaskStatus},
        storage::Storage,
    };
    let dir = tempfile::tempdir().unwrap();
    drop(GameStudioBackend::open(dir.path(), Arc::new(|_| {})).unwrap());
    let storage = Storage::new(dir.path());
    let session = SessionSnapshot {
        schema_version: 2,
        id: "eventless-session".into(),
        project_id: "project".into(),
        title: "Queued before spawn".into(),
        runtime: "codex-cli".into(),
        locale: "en-US".into(),
        created_at: "now".into(),
        updated_at: "now".into(),
        status: TaskStatus::Queued,
        active_task_id: Some("eventless-task".into()),
        thread_id: None,
        revision: 1,
        pinned_at: None,
        unread: false,
        archived_at: None,
        forked_from_session_id: None,
        pending_fork_thread_id: None,
        messages: vec![game_studio_backend::runtime::ProviderChatMessage::user(
            "Persisted user request",
        )],
    };
    storage.write_session_snapshot(&session).unwrap();
    storage.write_session_results(&session.id, &[]).unwrap();
    storage
        .write_session_index(&SessionIndex {
            schema_version: 2,
            sessions: vec![SessionMetadata {
                id: session.id.clone(),
                created_at: session.created_at.clone(),
                updated_at: session.updated_at.clone(),
                status: TaskStatus::Queued,
            }],
        })
        .unwrap();

    let first = GameStudioBackend::open(dir.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        first.list_sessions().unwrap()[0].status,
        TaskStatus::Interrupted
    );
    drop(first);

    let second = GameStudioBackend::open(dir.path(), Arc::new(|_| {})).unwrap();
    let recovered = &second.list_sessions().unwrap()[0];
    assert_eq!(recovered.status, TaskStatus::Interrupted);
    assert_eq!(recovered.messages[0].content, "Persisted user request");
}

#[test]
fn corrupt_later_session_does_not_truncate_the_index_during_open() {
    use game_studio_backend::{
        model::{SessionIndex, SessionMetadata, SessionSnapshot, TaskStatus},
        storage::Storage,
    };
    let dir = tempfile::tempdir().unwrap();
    drop(GameStudioBackend::open(dir.path(), Arc::new(|_| {})).unwrap());
    let storage = Storage::new(dir.path());
    let mut entries = vec![];
    for id in ["first", "second"] {
        let snapshot = SessionSnapshot {
            schema_version: 2,
            id: id.into(),
            project_id: "p".into(),
            title: "A".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
            created_at: "now".into(),
            updated_at: "now".into(),
            status: TaskStatus::Running,
            active_task_id: Some("t".into()),
            thread_id: None,
            revision: 1,
            pinned_at: None,
            unread: false,
            archived_at: None,
            forked_from_session_id: None,
            pending_fork_thread_id: None,
            messages: vec![],
        };
        storage.write_session_snapshot(&snapshot).unwrap();
        storage.write_session_results(id, &[]).unwrap();
        entries.push(SessionMetadata {
            id: id.into(),
            created_at: "now".into(),
            updated_at: "now".into(),
            status: TaskStatus::Running,
        });
    }
    storage
        .write_session_index(&SessionIndex {
            schema_version: 2,
            sessions: entries,
        })
        .unwrap();
    let path = dir.path().join("sessions/index.json");
    let source = std::fs::read(&path).unwrap();
    std::fs::write(dir.path().join("sessions/second/snapshot.json"), "broken").unwrap();
    assert!(GameStudioBackend::open(dir.path(), Arc::new(|_| {})).is_err());
    assert_eq!(std::fs::read(path).unwrap(), source);
}
