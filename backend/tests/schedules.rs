use game_studio_backend::backend::{
    CancelScheduledTaskRequest, CreateScheduledTaskRequest, CreateSessionRequest,
    GameStudioBackend, RegisterProjectRequest, UpdateScheduledTaskRequest,
};
use game_studio_backend::model::{
    SessionIndex, SessionMetadata, SessionSnapshot, TaskEvent, TaskEventKind, TaskStatus,
};
use game_studio_backend::schedules::{ScheduleCadence, ScheduleScope, ScheduledTaskStatus};
use game_studio_backend::storage::Storage;
use std::path::Path;
use std::sync::Arc;

#[cfg(unix)]
fn create_dir_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn create_dir_link(target: &Path, link: &Path) -> std::io::Result<()> {
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("mklink /J failed"))
    }
}

fn snapshot_fixture() -> SessionSnapshot {
    SessionSnapshot {
        schema_version: 2,
        id: "session".into(),
        project_id: "project".into(),
        title: "Session".into(),
        runtime: "codex-cli".into(),
        locale: "en-US".into(),
        created_at: "2026-09-09T00:00:00Z".into(),
        updated_at: "2026-09-09T00:00:00Z".into(),
        status: TaskStatus::Idle,
        active_task_id: None,
        thread_id: None,
        revision: 1,
        pinned_at: None,
        unread: false,
        archived_at: None,
        forked_from_session_id: None,
        pending_fork_thread_id: None,
        messages: Vec::new(),
    }
}

fn event_fixture() -> TaskEvent {
    TaskEvent::new(
        "task",
        "session",
        1,
        "2026-09-09T00:00:00Z",
        "codex-cli",
        TaskEventKind::TaskStarted,
    )
}

fn backend_with_project() -> (
    tempfile::TempDir,
    GameStudioBackend,
    game_studio_backend::state::ProjectRecord,
) {
    let data = tempfile::tempdir().unwrap();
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
    let project = backend
        .register_project(RegisterProjectRequest {
            path: project.display().to_string(),
        })
        .unwrap();
    (data, backend, project)
}

fn weekly_request(project_id: &str) -> CreateScheduledTaskRequest {
    CreateScheduledTaskRequest {
        title: "Weekday validation".into(),
        prompt: format!(
            "Run the local validation gates. {}PRIVATE_TAIL",
            "bounded context ".repeat(30)
        ),
        cadence: ScheduleCadence::Weekly {
            weekdays: vec![1, 2, 3, 4, 5],
            hour: 9,
            minute: 0,
            utc_offset_minutes: 420,
        },
        enabled: true,
        scope: ScheduleScope::Project {
            project_id: project_id.into(),
        },
        runtime: "codex-cli".into(),
    }
}

#[test]
fn session_snapshot_read_rejects_reparse_sessions_directory() {
    let state = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let outside_snapshot = outside.path().join("session/snapshot.json");
    std::fs::create_dir_all(outside_snapshot.parent().unwrap()).unwrap();
    std::fs::write(
        &outside_snapshot,
        serde_json::to_vec_pretty(&snapshot_fixture()).unwrap(),
    )
    .unwrap();
    create_dir_link(outside.path(), &state.path().join("sessions")).unwrap();

    let error = Storage::new(state.path())
        .read_session_snapshot("session")
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
}

#[test]
fn session_snapshot_write_rejects_reparse_sessions_directory() {
    let state = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    create_dir_link(outside.path(), &state.path().join("sessions")).unwrap();

    let error = Storage::new(state.path())
        .write_session_snapshot(&snapshot_fixture())
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert!(!outside.path().join("session/snapshot.json").exists());
}

#[test]
fn event_read_rejects_reparse_sessions_directory() {
    let state = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let outside_events = outside.path().join("session/events.jsonl");
    std::fs::create_dir_all(outside_events.parent().unwrap()).unwrap();
    let mut bytes = serde_json::to_vec(&event_fixture()).unwrap();
    bytes.push(b'\n');
    std::fs::write(&outside_events, &bytes).unwrap();
    create_dir_link(outside.path(), &state.path().join("sessions")).unwrap();

    let error = Storage::new(state.path())
        .read_events("session")
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert_eq!(std::fs::read(outside_events).unwrap(), bytes);
}

#[test]
fn event_append_rejects_reparse_sessions_directory_without_mutating_target() {
    let state = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let outside_events = outside.path().join("session/events.jsonl");
    std::fs::create_dir_all(outside_events.parent().unwrap()).unwrap();
    let mut before = serde_json::to_vec(&event_fixture()).unwrap();
    before.push(b'\n');
    std::fs::write(&outside_events, &before).unwrap();
    create_dir_link(outside.path(), &state.path().join("sessions")).unwrap();

    let error = Storage::new(state.path())
        .append_event(&event_fixture())
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert_eq!(std::fs::read(outside_events).unwrap(), before);
}

#[test]
fn session_index_read_rejects_reparse_sessions_directory() {
    let state = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let outside_index = outside.path().join("index.json");
    let bytes = serde_json::to_vec_pretty(&SessionIndex::default()).unwrap();
    std::fs::write(&outside_index, &bytes).unwrap();
    create_dir_link(outside.path(), &state.path().join("sessions")).unwrap();

    let error = Storage::new(state.path()).read_session_index().unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert_eq!(std::fs::read(outside_index).unwrap(), bytes);
}

#[test]
fn session_index_write_rejects_reparse_sessions_directory_without_mutating_target() {
    let state = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let outside_index = outside.path().join("index.json");
    let before = serde_json::to_vec_pretty(&SessionIndex::default()).unwrap();
    std::fs::write(&outside_index, &before).unwrap();
    create_dir_link(outside.path(), &state.path().join("sessions")).unwrap();
    let mut replacement = SessionIndex::default();
    replacement.sessions.push(SessionMetadata {
        id: "session".into(),
        created_at: "2026-09-09T00:00:00Z".into(),
        updated_at: "2026-09-09T00:00:00Z".into(),
        status: TaskStatus::Idle,
    });

    let error = Storage::new(state.path())
        .write_session_index(&replacement)
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert_eq!(std::fs::read(outside_index).unwrap(), before);
}

#[test]
fn backend_open_rejects_empty_reparse_sessions_directory() {
    let state = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    create_dir_link(outside.path(), &state.path().join("sessions")).unwrap();

    let error = GameStudioBackend::open(state.path(), Arc::new(|_| {}))
        .err()
        .expect("empty redirected sessions directory must fail closed");

    assert_eq!(error.code, "state_unreadable");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn create_list_and_reopen_persist_metadata_without_exposing_full_prompt() {
    let (data, backend, project) = backend_with_project();
    let created = backend
        .create_scheduled_task(weekly_request(&project.id))
        .unwrap();

    assert_eq!(created.status, ScheduledTaskStatus::Active);
    assert!(created.enabled);
    assert_eq!(created.revision, 1);
    assert!(created.next_run_at.is_some());
    assert!(created.prompt_summary.chars().count() <= 200);
    assert!(!created.prompt_summary.contains("PRIVATE_TAIL"));
    let json = serde_json::to_value(&created).unwrap();
    assert!(json.get("prompt").is_none());
    assert!(json.get("credential").is_none());
    assert_eq!(
        backend.list_scheduled_tasks().unwrap(),
        vec![created.clone()]
    );

    drop(backend);
    let reopened = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(reopened.list_scheduled_tasks().unwrap(), vec![created]);
}

#[test]
fn disabled_create_is_paused_without_a_next_run() {
    let (_data, backend, project) = backend_with_project();
    let mut request = weekly_request(&project.id);
    request.enabled = false;

    let created = backend.create_scheduled_task(request).unwrap();

    assert_eq!(created.status, ScheduledTaskStatus::Paused);
    assert_eq!(created.revision, 1);
    assert!(!created.enabled);
    assert!(created.next_run_at.is_none());
}

#[test]
fn expired_once_can_be_paused_and_edited_but_cannot_be_enabled() {
    let (_data, backend, project) = backend_with_project();
    let past = ScheduleCadence::Once {
        run_at: "2020-01-01T00:00:00Z".into(),
    };
    let mut request = weekly_request(&project.id);
    request.cadence = past;
    request.enabled = false;
    let created = backend.create_scheduled_task(request).unwrap();
    assert_eq!(created.status, ScheduledTaskStatus::Paused);
    assert!(created.next_run_at.is_none());

    let edited = backend
        .update_scheduled_task(UpdateScheduledTaskRequest {
            id: created.id.clone(),
            expected_revision: created.revision,
            title: Some("Expired validation (paused)".into()),
            prompt: None,
            cadence: None,
            enabled: None,
            scope: None,
            runtime: None,
        })
        .unwrap();
    assert_eq!(edited.title, "Expired validation (paused)");
    assert_eq!(edited.status, ScheduledTaskStatus::Paused);
    assert!(edited.next_run_at.is_none());

    let error = backend
        .update_scheduled_task(UpdateScheduledTaskRequest {
            id: created.id,
            expected_revision: edited.revision,
            title: None,
            prompt: None,
            cadence: None,
            enabled: Some(true),
            scope: None,
            runtime: None,
        })
        .unwrap_err();
    assert_eq!(error.code, "schedule_invalid");
}

#[test]
fn strict_requests_reject_unknown_fields_and_free_form_cadence() {
    assert!(serde_json::from_str::<CreateScheduledTaskRequest>(
        r#"{"title":"Build","prompt":"Run tests","cadence":{"type":"daily","hour":9,"minute":0,"utcOffsetMinutes":0},"enabled":true,"scope":{"type":"workspace"},"runtime":"codex-cli","credential":"secret"}"#
    )
    .is_err());
    assert!(serde_json::from_str::<CreateScheduledTaskRequest>(
        r#"{"title":"Build","prompt":"Run tests","cadence":{"type":"cron","expression":"* * * * *"},"enabled":true,"scope":{"type":"workspace"},"runtime":"codex-cli"}"#
    )
    .is_err());
    assert!(serde_json::from_str::<CancelScheduledTaskRequest>(
        r#"{"id":"task","expectedRevision":1,"path":"../outside"}"#
    )
    .is_err());
}

#[test]
fn invalid_cadence_bounds_and_scope_fail_without_materializing_state() {
    let (data, backend, project) = backend_with_project();
    let invalid = [
        ScheduleCadence::Weekly {
            weekdays: vec![],
            hour: 9,
            minute: 0,
            utc_offset_minutes: 0,
        },
        ScheduleCadence::Weekly {
            weekdays: vec![1, 1],
            hour: 9,
            minute: 0,
            utc_offset_minutes: 0,
        },
        ScheduleCadence::Daily {
            hour: 24,
            minute: 0,
            utc_offset_minutes: 0,
        },
        ScheduleCadence::Daily {
            hour: 9,
            minute: 60,
            utc_offset_minutes: 0,
        },
        ScheduleCadence::Daily {
            hour: 9,
            minute: 0,
            utc_offset_minutes: 900,
        },
        ScheduleCadence::Once {
            run_at: "2020-01-01T00:00:00Z".into(),
        },
    ];
    for cadence in invalid {
        let mut request = weekly_request(&project.id);
        request.cadence = cadence;
        assert_eq!(
            backend.create_scheduled_task(request).unwrap_err().code,
            "schedule_invalid"
        );
    }

    let mut missing_project = weekly_request("missing-project");
    missing_project.scope = ScheduleScope::Project {
        project_id: "missing-project".into(),
    };
    assert_eq!(
        backend
            .create_scheduled_task(missing_project)
            .unwrap_err()
            .code,
        "schedule_scope_invalid"
    );
    assert!(!data.path().join("schedules/index.json").exists());
}

#[test]
fn session_scope_must_reference_an_existing_session() {
    let (_data, mut backend, project) = backend_with_project();
    let mut request = weekly_request(&project.id);
    request.scope = ScheduleScope::Session {
        session_id: "missing-session".into(),
    };
    assert_eq!(
        backend.create_scheduled_task(request).unwrap_err().code,
        "schedule_scope_invalid"
    );

    let session = backend
        .create_session(CreateSessionRequest {
            project_id: project.id.clone(),
            title: "Daily work".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let mut request = weekly_request(&project.id);
    request.scope = ScheduleScope::Session {
        session_id: session.id.clone(),
    };
    let created = backend.create_scheduled_task(request).unwrap();
    assert_eq!(
        created.scope,
        ScheduleScope::Session {
            session_id: session.id
        }
    );
}

#[test]
fn recovered_session_scope_rejects_session_whose_project_is_no_longer_registered() {
    let (data, mut backend, project) = backend_with_project();
    let session = backend
        .create_session(CreateSessionRequest {
            project_id: project.id.clone(),
            title: "Orphaned project session".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let mut request = weekly_request(&project.id);
    request.scope = ScheduleScope::Session {
        session_id: session.id.clone(),
    };
    backend.create_scheduled_task(request).unwrap();
    drop(backend);

    let workspace_path = data.path().join("workspace.json");
    let mut workspace: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&workspace_path).unwrap()).unwrap();
    workspace["projects"] = serde_json::Value::Array(Vec::new());
    std::fs::write(
        &workspace_path,
        serde_json::to_vec_pretty(&workspace).unwrap(),
    )
    .unwrap();

    let preserved_paths = [
        data.path().join("schedules/index.json"),
        data.path().join("sessions/index.json"),
        data.path()
            .join("sessions")
            .join(&session.id)
            .join("snapshot.json"),
        data.path()
            .join("sessions")
            .join(&session.id)
            .join("results.json"),
    ];
    let before: Vec<_> = preserved_paths
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect();

    let error = GameStudioBackend::open(data.path(), Arc::new(|_| {}))
        .err()
        .expect("orphaned session scope must fail closed");

    assert_eq!(error.code, "state_corrupt");
    for (path, expected) in preserved_paths.iter().zip(before) {
        assert_eq!(std::fs::read(path).unwrap(), expected);
    }
}

#[test]
fn update_uses_optimistic_revision_and_cancel_is_a_soft_terminal_change() {
    let (_data, backend, project) = backend_with_project();
    let created = backend
        .create_scheduled_task(weekly_request(&project.id))
        .unwrap();
    let paused = backend
        .update_scheduled_task(UpdateScheduledTaskRequest {
            id: created.id.clone(),
            expected_revision: 1,
            title: None,
            prompt: None,
            cadence: None,
            enabled: Some(false),
            scope: None,
            runtime: None,
        })
        .unwrap();
    assert_eq!(paused.status, ScheduledTaskStatus::Paused);
    assert_eq!(paused.revision, 2);
    assert!(!paused.enabled);
    assert!(paused.next_run_at.is_none());

    let resumed = backend
        .update_scheduled_task(UpdateScheduledTaskRequest {
            id: created.id.clone(),
            expected_revision: 2,
            title: None,
            prompt: None,
            cadence: None,
            enabled: Some(true),
            scope: None,
            runtime: None,
        })
        .unwrap();
    assert_eq!(resumed.status, ScheduledTaskStatus::Active);
    assert_eq!(resumed.revision, 3);
    assert!(resumed.enabled);
    assert!(resumed.next_run_at.is_some());

    let stale = backend
        .update_scheduled_task(UpdateScheduledTaskRequest {
            id: created.id.clone(),
            expected_revision: 1,
            title: Some("Stale title".into()),
            prompt: None,
            cadence: None,
            enabled: None,
            scope: None,
            runtime: None,
        })
        .unwrap_err();
    assert_eq!(stale.code, "schedule_conflict");
    assert_eq!(
        backend.list_scheduled_tasks().unwrap()[0].title,
        paused.title
    );

    let cancelled = backend
        .cancel_scheduled_task(CancelScheduledTaskRequest {
            id: created.id.clone(),
            expected_revision: 3,
        })
        .unwrap();
    assert_eq!(cancelled.status, ScheduledTaskStatus::Cancelled);
    assert_eq!(cancelled.revision, 4);
    assert!(!cancelled.enabled);
    assert!(cancelled.next_run_at.is_none());

    assert_eq!(
        backend
            .update_scheduled_task(UpdateScheduledTaskRequest {
                id: created.id,
                expected_revision: 4,
                title: None,
                prompt: None,
                cadence: None,
                enabled: Some(true),
                scope: None,
                runtime: None,
            })
            .unwrap_err()
            .code,
        "schedule_terminal"
    );
}

#[test]
fn empty_patch_and_oversized_or_control_text_are_rejected() {
    let (_data, backend, project) = backend_with_project();
    let created = backend
        .create_scheduled_task(weekly_request(&project.id))
        .unwrap();
    assert_eq!(
        backend
            .update_scheduled_task(UpdateScheduledTaskRequest {
                id: created.id,
                expected_revision: 1,
                title: None,
                prompt: None,
                cadence: None,
                enabled: None,
                scope: None,
                runtime: None,
            })
            .unwrap_err()
            .code,
        "schedule_invalid"
    );

    let mut request = weekly_request(&project.id);
    request.title = "x".repeat(201);
    assert_eq!(
        backend.create_scheduled_task(request).unwrap_err().code,
        "schedule_invalid"
    );
    let mut request = weekly_request(&project.id);
    request.prompt = "x".repeat(32 * 1024 + 1);
    assert_eq!(
        backend.create_scheduled_task(request).unwrap_err().code,
        "schedule_invalid"
    );
    let mut request = weekly_request(&project.id);
    request.prompt = "run\u{0000}secret".into();
    assert_eq!(
        backend.create_scheduled_task(request).unwrap_err().code,
        "schedule_invalid"
    );
}

#[test]
fn missing_state_lists_empty_and_corrupt_or_duplicate_state_is_preserved() {
    let data = tempfile::tempdir().unwrap();
    let backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    assert!(backend.list_scheduled_tasks().unwrap().is_empty());
    assert!(!data.path().join("schedules/index.json").exists());
    drop(backend);

    let path = data.path().join("schedules/index.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let corrupt = b"{not-json";
    std::fs::write(&path, corrupt).unwrap();
    assert_eq!(
        GameStudioBackend::open(data.path(), Arc::new(|_| {}))
            .err()
            .expect("corrupt schedule state must fail")
            .code,
        "state_corrupt"
    );
    assert_eq!(std::fs::read(&path).unwrap(), corrupt);

    std::fs::remove_file(&path).unwrap();
    let (duplicate_data, duplicate_backend, project) = backend_with_project();
    duplicate_backend
        .create_scheduled_task(weekly_request(&project.id))
        .unwrap();
    drop(duplicate_backend);
    let duplicate_path = duplicate_data.path().join("schedules/index.json");
    let mut document: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&duplicate_path).unwrap()).unwrap();
    let duplicate = document["tasks"][0].clone();
    document["tasks"].as_array_mut().unwrap().push(duplicate);
    let duplicate_bytes = serde_json::to_vec_pretty(&document).unwrap();
    std::fs::write(&duplicate_path, &duplicate_bytes).unwrap();
    assert_eq!(
        GameStudioBackend::open(duplicate_data.path(), Arc::new(|_| {}))
            .err()
            .expect("duplicate schedule ids must fail")
            .code,
        "state_corrupt"
    );
    assert_eq!(std::fs::read(duplicate_path).unwrap(), duplicate_bytes);
}
