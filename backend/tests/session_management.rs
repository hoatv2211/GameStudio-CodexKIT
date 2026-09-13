use game_studio_backend::backend::{
    CreateScheduledTaskRequest, CreateSessionRequest, DeleteSessionRequest, ForkSessionRequest,
    GameStudioBackend, RegisterProjectRequest, SessionMutation, StartTaskRequest,
    UpdateSessionRequest,
};
use game_studio_backend::model::SessionSnapshot;
use game_studio_backend::runtime::{CodexCliAdapter, ProviderChatMessage};
use game_studio_backend::schedules::{ScheduleCadence, ScheduleScope};
use game_studio_backend::state::ProviderInput;
use game_studio_backend::storage::Storage;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

fn registered_backend(
    data_root: &std::path::Path,
    project_root: &std::path::Path,
) -> (GameStudioBackend, String) {
    std::fs::create_dir_all(project_root.join("Assets")).unwrap();
    std::fs::create_dir_all(project_root.join("ProjectSettings")).unwrap();
    std::fs::write(
        project_root.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1",
    )
    .unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(project_root)
        .status()
        .unwrap()
        .success());
    let mut backend = GameStudioBackend::open(data_root, Arc::new(|_| {})).unwrap();
    let project = backend
        .register_project(RegisterProjectRequest {
            path: project_root.display().to_string(),
        })
        .unwrap();
    (backend, project.id)
}

#[test]
fn legacy_snapshot_defaults() {
    let snapshot: SessionSnapshot = serde_json::from_value(serde_json::json!({
        "schemaVersion": 2,
        "id": "session-legacy",
        "projectId": "project-1",
        "title": "Legacy session",
        "runtime": "codex-cli",
        "locale": "en-US",
        "createdAt": "2026-09-12T00:00:00Z",
        "updatedAt": "2026-09-12T00:00:00Z",
        "status": "idle",
        "activeTaskId": null,
        "threadId": null,
        "messages": []
    }))
    .unwrap();

    assert_eq!(snapshot.revision, 0);
    assert_eq!(snapshot.pinned_at, None);
    assert!(!snapshot.unread);
    assert_eq!(snapshot.archived_at, None);
    assert_eq!(snapshot.forked_from_session_id, None);
    assert_eq!(snapshot.pending_fork_thread_id, None);
}

#[test]
fn session_management_updates_survive_restart() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Original title".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();

    let renamed = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
            mutation: SessionMutation::Rename {
                title: "Persistent title".into(),
            },
        })
        .unwrap();
    let pinned = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: renamed.revision,
            mutation: SessionMutation::SetPinned { pinned: true },
        })
        .unwrap();
    let unread = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: pinned.revision,
            mutation: SessionMutation::SetUnread { unread: true },
        })
        .unwrap();
    let archived = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: unread.revision,
            mutation: SessionMutation::SetArchived { archived: true },
        })
        .unwrap();
    assert!(archived.archived_at.is_some());
    drop(backend);

    let mut reopened = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let recovered = reopened.list_sessions().unwrap().remove(0);
    assert_eq!(recovered.title, "Persistent title");
    assert!(recovered.pinned_at.is_some());
    assert!(recovered.unread);
    assert!(recovered.archived_at.is_some());
    assert_eq!(recovered.revision, archived.revision);

    let unarchived = reopened
        .update_session(UpdateSessionRequest {
            session_id: recovered.id,
            expected_revision: recovered.revision,
            mutation: SessionMutation::SetArchived { archived: false },
        })
        .unwrap();
    assert!(unarchived.archived_at.is_none());
}

#[test]
fn stale_revision_does_not_overwrite_durable_metadata() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Original title".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let renamed = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
            mutation: SessionMutation::Rename {
                title: "Current title".into(),
            },
        })
        .unwrap();

    let error = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
            mutation: SessionMutation::Rename {
                title: "Stale overwrite".into(),
            },
        })
        .unwrap_err();

    assert_eq!(error.code, "session_conflict");
    let current = backend
        .list_sessions()
        .unwrap()
        .into_iter()
        .find(|session| session.id == created.id)
        .unwrap();
    assert_eq!(current.title, renamed.title);
    assert_eq!(current.revision, renamed.revision);
}

#[test]
fn active_session_cannot_be_archived() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (port, release, server) = blocking_provider_server();
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let provider = backend
        .save_provider(ProviderInput {
            name: "Blocking provider".into(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
            model: "fixture".into(),
            protocol: "openai-compatible".into(),
        })
        .unwrap();
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Active session".into(),
            runtime: "openai-compatible".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let started = backend
        .start_task(StartTaskRequest {
            session_id: created.id.clone(),
            prompt: "Wait for release".into(),
            model: None,
            provider_id: Some(provider.id),
            credential: None,
            skill_ids: None,
        })
        .unwrap();

    let error = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id,
            expected_revision: created.revision,
            mutation: SessionMutation::SetArchived { archived: true },
        })
        .unwrap_err();

    assert_eq!(error.code, "session_active");
    release.send(()).unwrap();
    wait_for_terminal(&backend, &started.session_id);
    server.join().unwrap();
}

#[test]
fn archived_session_rejects_new_turns_before_runtime_validation() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Archived session".into(),
            runtime: "openai-compatible".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let archived = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id,
            expected_revision: created.revision,
            mutation: SessionMutation::SetArchived { archived: true },
        })
        .unwrap();

    let error = backend
        .send_session_turn(StartTaskRequest {
            session_id: archived.id,
            prompt: "Do not run".into(),
            model: None,
            provider_id: None,
            credential: None,
            skill_ids: None,
        })
        .unwrap_err();

    assert_eq!(error.code, "session_archived");
}

#[test]
fn provider_fork_creates_durable_source_lineage() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let source = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Provider source".into(),
            runtime: "openai-compatible".into(),
            locale: "vi-VN".into(),
        })
        .unwrap();

    drop(backend);
    let storage = Storage::new(data.path());
    let mut source_snapshot = storage.read_session_snapshot(&source.id).unwrap();
    source_snapshot.messages = vec![
        ProviderChatMessage::user("Original question"),
        ProviderChatMessage {
            role: "assistant".into(),
            content: "Original answer".into(),
        },
    ];
    storage.write_session_snapshot(&source_snapshot).unwrap();
    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let fork = backend
        .fork_session(ForkSessionRequest {
            source_session_id: source.id.clone(),
            expected_revision: source.revision,
        })
        .unwrap();

    assert_ne!(fork.id, source.id);
    assert_eq!(fork.project_id, source.project_id);
    assert_eq!(fork.runtime, source.runtime);
    assert_eq!(fork.locale, source.locale);
    assert_eq!(fork.title, "Provider source (fork)");
    assert_eq!(
        fork.forked_from_session_id.as_deref(),
        Some(source.id.as_str())
    );
    assert_eq!(fork.revision, 1);
    assert_eq!(fork.messages, source_snapshot.messages);
    drop(backend);

    let reopened = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    assert!(reopened
        .list_sessions()
        .unwrap()
        .iter()
        .any(|session| session.id == fork.id
            && session.forked_from_session_id == fork.forked_from_session_id));
}

#[test]
fn codex_fork_survives_restart_and_binds_the_new_thread() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let source = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Codex source".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    drop(backend);

    let storage = Storage::new(data.path());
    let mut source_snapshot = storage.read_session_snapshot(&source.id).unwrap();
    source_snapshot.thread_id = Some("thread-source".into());
    storage.write_session_snapshot(&source_snapshot).unwrap();

    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let fork = backend
        .fork_session(ForkSessionRequest {
            source_session_id: source.id,
            expected_revision: source.revision,
        })
        .unwrap();
    drop(backend);

    let pending = storage.read_session_snapshot(&fork.id).unwrap();
    assert_eq!(pending.thread_id, None);
    assert_eq!(
        pending.pending_fork_thread_id.as_deref(),
        Some("thread-source")
    );

    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let mut reopened = GameStudioBackend::open(
        data.path(),
        Arc::new(move |event| captured.lock().unwrap().push(event)),
    )
    .unwrap();
    reopened.set_codex_adapter_for_tests(CodexCliAdapter::fixture_for_tests());
    let started = reopened
        .send_session_turn(StartTaskRequest {
            session_id: fork.id.clone(),
            prompt: "Continue from the fork".into(),
            model: None,
            provider_id: None,
            credential: None,
            skill_ids: None,
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline
        && !events.lock().unwrap().iter().any(|event| {
            event.task_id == started.task_id
                && matches!(
                    event.kind,
                    game_studio_backend::model::TaskEventKind::TaskCompleted
                )
        })
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(events.lock().unwrap().iter().any(|event| {
        event.task_id == started.task_id
            && matches!(
                event.kind,
                game_studio_backend::model::TaskEventKind::TaskCompleted
            )
    }));

    let bound = storage.read_session_snapshot(&fork.id).unwrap();
    assert_eq!(bound.thread_id.as_deref(), Some("thread-fixture"));
    assert_eq!(bound.pending_fork_thread_id, None);
}

#[test]
fn archived_session_delete_removes_all_artifacts_and_survives_restart() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Delete all artifacts".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let archived = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
            mutation: SessionMutation::SetArchived { archived: true },
        })
        .unwrap();
    let storage = Storage::new(data.path());
    let session_dir = data.path().join("sessions").join(&created.id);
    std::fs::write(session_dir.join("events.jsonl"), b"{\"fixture\":true}\n").unwrap();
    storage
        .append_tool_receipt(&created.id, br#"{"fixture":true}"#)
        .unwrap();
    storage
        .write_tool_recovery(
            &created.id,
            "recovery-1",
            Some("before"),
            &serde_json::json!({"fixture": true}),
        )
        .unwrap();
    for path in [
        "snapshot.json",
        "results.json",
        "events.jsonl",
        "tool-receipts.jsonl",
        "tool-recovery/recovery-1.manifest.json",
        "tool-recovery/recovery-1.previous.txt",
    ] {
        assert!(session_dir.join(path).is_file(), "missing fixture {path}");
    }

    backend
        .delete_session(DeleteSessionRequest {
            session_id: created.id.clone(),
            expected_revision: archived.revision,
        })
        .unwrap();

    assert!(!session_dir.exists());
    assert!(storage
        .read_session_index()
        .unwrap()
        .sessions
        .iter()
        .all(|session| session.id != created.id));
    drop(backend);
    let reopened = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    assert!(reopened.list_sessions().unwrap().is_empty());
}

#[test]
fn delete_rejects_unarchived_and_stale_sessions_without_changing_state() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Guarded delete".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();

    let unarchived = backend
        .delete_session(DeleteSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
        })
        .unwrap_err();
    assert_eq!(unarchived.code, "session_not_archived");

    let archived = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
            mutation: SessionMutation::SetArchived { archived: true },
        })
        .unwrap();
    let stale = backend
        .delete_session(DeleteSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
        })
        .unwrap_err();
    assert_eq!(stale.code, "session_conflict");
    assert!(backend
        .list_sessions()
        .unwrap()
        .iter()
        .any(|session| session.id == created.id && session.revision == archived.revision));
}

#[test]
fn active_session_cannot_be_deleted() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (port, release, server) = blocking_provider_server();
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let provider = backend
        .save_provider(ProviderInput {
            name: "Blocking provider".into(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
            model: "fixture".into(),
            protocol: "openai-compatible".into(),
        })
        .unwrap();
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Active delete guard".into(),
            runtime: "openai-compatible".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let started = backend
        .start_task(StartTaskRequest {
            session_id: created.id.clone(),
            prompt: "Wait for release".into(),
            model: None,
            provider_id: Some(provider.id),
            credential: None,
            skill_ids: None,
        })
        .unwrap();

    let error = backend
        .delete_session(DeleteSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
        })
        .unwrap_err();

    assert_eq!(error.code, "session_active");
    release.send(()).unwrap();
    wait_for_terminal(&backend, &started.session_id);
    server.join().unwrap();
}

#[test]
fn session_scoped_schedule_blocks_delete() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Scheduled session".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let archived = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
            mutation: SessionMutation::SetArchived { archived: true },
        })
        .unwrap();
    backend
        .create_scheduled_task(CreateScheduledTaskRequest {
            title: "Keep reference".into(),
            prompt: "Inspect the archived session safely.".into(),
            cadence: ScheduleCadence::Daily {
                hour: 9,
                minute: 0,
                utc_offset_minutes: 420,
            },
            enabled: false,
            scope: ScheduleScope::Session {
                session_id: created.id.clone(),
            },
            runtime: "codex-cli".into(),
        })
        .unwrap();

    let error = backend
        .delete_session(DeleteSessionRequest {
            session_id: created.id.clone(),
            expected_revision: archived.revision,
        })
        .unwrap_err();

    assert_eq!(error.code, "session_referenced");
    assert!(data
        .path()
        .join("sessions")
        .join(created.id)
        .join("snapshot.json")
        .is_file());
}

#[test]
fn unknown_session_artifact_fails_closed_without_partial_delete() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Unknown artifact guard".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let archived = backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
            mutation: SessionMutation::SetArchived { archived: true },
        })
        .unwrap();
    let session_dir = data.path().join("sessions").join(&created.id);
    std::fs::write(session_dir.join("unknown.bin"), b"preserve").unwrap();

    let error = backend
        .delete_session(DeleteSessionRequest {
            session_id: created.id.clone(),
            expected_revision: archived.revision,
        })
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert!(session_dir.join("snapshot.json").is_file());
    assert_eq!(
        std::fs::read(session_dir.join("unknown.bin")).unwrap(),
        b"preserve"
    );
    assert!(backend
        .list_sessions()
        .unwrap()
        .iter()
        .any(|session| session.id == created.id));
}

#[test]
fn interrupted_delete_quarantine_is_completed_on_restart() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    let (mut backend, project_id) = registered_backend(data.path(), &project);
    let created = backend
        .create_session(CreateSessionRequest {
            project_id,
            title: "Interrupted delete recovery".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    backend
        .update_session(UpdateSessionRequest {
            session_id: created.id.clone(),
            expected_revision: created.revision,
            mutation: SessionMutation::SetArchived { archived: true },
        })
        .unwrap();
    drop(backend);

    let storage = Storage::new(data.path());
    let mut index = storage.read_session_index().unwrap();
    index.sessions.retain(|session| session.id != created.id);
    storage.write_session_index(&index).unwrap();
    let session_dir = data.path().join("sessions").join(&created.id);
    let quarantine_dir = data.path().join("session-deletes").join(&created.id);
    std::fs::create_dir_all(quarantine_dir.parent().unwrap()).unwrap();
    std::fs::rename(&session_dir, &quarantine_dir).unwrap();

    let reopened = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();

    assert!(reopened
        .list_sessions()
        .unwrap()
        .iter()
        .all(|session| session.id != created.id));
    assert!(!session_dir.exists());
    assert!(!quarantine_dir.exists());
}

fn blocking_provider_server() -> (u16, mpsc::Sender<()>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (release, released) = mpsc::channel();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut chunk = [0u8; 4096];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = stream.read(&mut chunk).unwrap();
            assert!(read > 0);
            request.extend_from_slice(&chunk[..read]);
        }
        released.recv_timeout(Duration::from_secs(5)).unwrap();
        let body = "data: {\"choices\":[{\"delta\":{\"content\":\"Done\"}}]}\n\ndata: [DONE]\n\n";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    (port, release, server)
}

fn wait_for_terminal(backend: &GameStudioBackend, session_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let session = backend
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|session| session.id == session_id)
            .unwrap();
        if session.status.is_terminal() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("provider task did not reach a terminal state");
}
