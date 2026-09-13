use game_studio_backend::storage::Storage;
use std::path::Path;

#[cfg(unix)]
fn create_file_symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn create_dir_junction(target: &Path, link: &Path) -> std::io::Result<()> {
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

fn bundle_fixture() -> (
    game_studio_backend::model::SessionSnapshot,
    game_studio_backend::model::SessionIndex,
) {
    use game_studio_backend::model::{SessionIndex, SessionMetadata, SessionSnapshot, TaskStatus};
    let snapshot = SessionSnapshot {
        schema_version: 2,
        id: "session".into(),
        project_id: "project".into(),
        title: "Session".into(),
        runtime: "codex-cli".into(),
        locale: "en-US".into(),
        created_at: "created".into(),
        updated_at: "updated".into(),
        status: TaskStatus::Idle,
        active_task_id: None,
        thread_id: None,
        revision: 1,
        pinned_at: None,
        unread: false,
        archived_at: None,
        forked_from_session_id: None,
        pending_fork_thread_id: None,
        messages: vec![],
    };
    let index = SessionIndex {
        schema_version: 2,
        sessions: vec![SessionMetadata {
            id: snapshot.id.clone(),
            created_at: snapshot.created_at.clone(),
            updated_at: snapshot.updated_at.clone(),
            status: snapshot.status.clone(),
        }],
    };
    (snapshot, index)
}

fn write_raw_results(root: &Path, value: serde_json::Value) {
    let path = root.join("sessions/session/results.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
}

#[test]
fn migration_adds_defaults_and_preserves_unknown_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace.json");
    std::fs::write(
        &path,
        br#"{"schemaVersion":1,"providers":[],"custom":{"keep":true}}"#,
    )
    .unwrap();
    let result = Storage::new(dir.path()).migrate_v1_to_v2().unwrap();
    assert_eq!(result["schemaVersion"], 2);
    assert_eq!(result["custom"]["keep"], true);
    assert_eq!(result["settings"]["locale"], "en-US");
    assert_eq!(result["settings"]["safetyMode"], "governed_developer");
    assert_eq!(result["settings"]["defaultRuntime"], "codex-cli");
}

#[test]
fn corrupt_source_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace.json");
    let bytes = b"{not-json";
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(
        Storage::new(dir.path())
            .migrate_v1_to_v2()
            .unwrap_err()
            .code,
        "state_corrupt"
    );
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn event_storage_uses_expected_session_tree() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::new(dir.path());
    let event = game_studio_backend::model::TaskEvent::new(
        "task",
        "session",
        1,
        "now",
        "codex-cli",
        game_studio_backend::model::TaskEventKind::TaskStarted,
    );
    storage.append_event(&event).unwrap();
    assert!(dir.path().join("sessions/session/events.jsonl").exists());
}

#[test]
fn read_events_rejects_oversized_individual_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sessions/session/events.jsonl");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        vec![b'x'; game_studio_backend::storage::MAX_MESSAGE_BYTES + 1],
    )
    .unwrap();
    assert_eq!(
        Storage::new(dir.path())
            .read_events("session")
            .unwrap_err()
            .code,
        "event_bounds"
    );
}

#[test]
fn read_session_results_rejects_unsafe_persisted_artifact_paths() {
    for artifact_path in [
        "C:/outside/report.txt",
        "/outside/report.txt",
        "../secret.txt",
        "out/\u{0007}report.txt",
    ] {
        let dir = tempfile::tempdir().unwrap();
        write_raw_results(
            dir.path(),
            serde_json::json!([{
                "commandLabel": "build",
                "exitCode": 0,
                "durationMs": 1,
                "summary": "ok",
                "artifactPath": artifact_path
            }]),
        );

        assert_eq!(
            Storage::new(dir.path())
                .read_session_results("session")
                .unwrap_err()
                .code,
            "state_corrupt",
            "unsafe persisted artifact path was accepted: {artifact_path:?}"
        );
    }
}

#[test]
fn read_session_results_rejects_persisted_control_characters() {
    for (command_label, summary) in [("build\nsecret", "ok"), ("build", "ok\u{0007}")] {
        let dir = tempfile::tempdir().unwrap();
        write_raw_results(
            dir.path(),
            serde_json::json!([{
                "commandLabel": command_label,
                "exitCode": 0,
                "durationMs": 1,
                "summary": summary,
                "artifactPath": "out/report.txt"
            }]),
        );

        assert_eq!(
            Storage::new(dir.path())
                .read_session_results("session")
                .unwrap_err()
                .code,
            "state_corrupt"
        );
    }
}

#[test]
fn read_session_results_rejects_persisted_text_over_limits() {
    for (command_label, summary) in [
        ("x".repeat(257), "ok".into()),
        ("build".into(), "x".repeat(4097)),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write_raw_results(
            dir.path(),
            serde_json::json!([{
                "commandLabel": command_label,
                "exitCode": 0,
                "durationMs": 1,
                "summary": summary,
                "artifactPath": "out/report.txt"
            }]),
        );

        assert_eq!(
            Storage::new(dir.path())
                .read_session_results("session")
                .unwrap_err()
                .code,
            "state_bounds"
        );
    }
}

#[test]
fn bundle_preflight_failure_preserves_zero_byte_preimage_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::new(dir.path());
    let (snapshot, index) = bundle_fixture();
    let snapshot_path = dir.path().join("sessions/session/snapshot.json");
    let results_path = dir.path().join("sessions/session/results.json");
    std::fs::create_dir_all(snapshot_path.parent().unwrap()).unwrap();
    std::fs::write(&snapshot_path, []).unwrap();
    std::fs::create_dir(&results_path).unwrap();

    assert!(storage
        .persist_session_bundle(&snapshot, &[], &index)
        .is_err());
    assert!(snapshot_path.is_file());
    assert_eq!(std::fs::read(snapshot_path).unwrap(), Vec::<u8>::new());
}

#[test]
fn bundle_unreadable_preimage_fails_before_mutating_any_projection() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::new(dir.path());
    let (snapshot, index) = bundle_fixture();
    let snapshot_path = dir.path().join("sessions/session/snapshot.json");
    let results_path = dir.path().join("sessions/session/results.json");
    let index_path = dir.path().join("sessions/index.json");
    std::fs::create_dir_all(snapshot_path.parent().unwrap()).unwrap();
    std::fs::write(&snapshot_path, b"snapshot-before").unwrap();
    std::fs::create_dir(&results_path).unwrap();
    std::fs::create_dir_all(index_path.parent().unwrap()).unwrap();
    std::fs::write(&index_path, b"index-before").unwrap();

    let error = storage
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap_err();
    assert_eq!(error.code, "state_unreadable");
    assert_eq!(std::fs::read(snapshot_path).unwrap(), b"snapshot-before");
    assert_eq!(std::fs::read(index_path).unwrap(), b"index-before");
    assert!(results_path.is_dir());
}

#[test]
fn bundle_persists_all_three_projections_into_empty_root() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::new(dir.path());
    let (snapshot, index) = bundle_fixture();

    storage
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap();

    assert!(dir.path().join("sessions/session/snapshot.json").is_file());
    assert!(dir.path().join("sessions/session/results.json").is_file());
    assert!(dir.path().join("sessions/index.json").is_file());
    assert_eq!(
        storage.read_session_snapshot("session").unwrap().id,
        "session"
    );
    assert!(storage.read_session_results("session").unwrap().is_empty());
    assert_eq!(
        storage.read_session_index().unwrap().sessions[0].id,
        "session"
    );
}

#[test]
#[cfg(unix)]
fn bundle_dangling_link_preimage_fails_closed_without_mutating_projections() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::new(dir.path());
    let (snapshot, index) = bundle_fixture();
    let snapshot_path = dir.path().join("sessions/session/snapshot.json");
    let dangling_target = dir.path().join("missing-snapshot.json");
    let results_path = dir.path().join("sessions/session/results.json");
    let index_path = dir.path().join("sessions/index.json");
    std::fs::create_dir_all(snapshot_path.parent().unwrap()).unwrap();
    create_file_symlink(&dangling_target, &snapshot_path).unwrap();
    std::fs::write(&results_path, b"results-before").unwrap();
    std::fs::write(&index_path, b"index-before").unwrap();

    let error = storage
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert!(std::fs::symlink_metadata(&snapshot_path)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(std::fs::read_link(&snapshot_path).unwrap(), dangling_target);
    assert_eq!(std::fs::read(&results_path).unwrap(), b"results-before");
    assert_eq!(std::fs::read(&index_path).unwrap(), b"index-before");
}

#[test]
#[cfg(unix)]
fn bundle_live_link_preimage_fails_closed_without_mutating_target() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::new(dir.path());
    let (snapshot, index) = bundle_fixture();
    let snapshot_path = dir.path().join("sessions/session/snapshot.json");
    let link_target = dir.path().join("linked-snapshot.json");
    let results_path = dir.path().join("sessions/session/results.json");
    let index_path = dir.path().join("sessions/index.json");
    std::fs::create_dir_all(snapshot_path.parent().unwrap()).unwrap();
    std::fs::write(&link_target, b"target-before").unwrap();
    create_file_symlink(&link_target, &snapshot_path).unwrap();
    std::fs::write(&results_path, b"results-before").unwrap();
    std::fs::write(&index_path, b"index-before").unwrap();

    let error = storage
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert!(std::fs::symlink_metadata(&snapshot_path)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(std::fs::read(&link_target).unwrap(), b"target-before");
    assert_eq!(std::fs::read(&results_path).unwrap(), b"results-before");
    assert_eq!(std::fs::read(&index_path).unwrap(), b"index-before");
}

#[test]
#[cfg(unix)]
fn bundle_linked_ancestor_fails_before_writing_outside_state_root() {
    let dir = tempfile::tempdir().unwrap();
    let state_root = dir.path().join("state");
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&state_root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, state_root.join("sessions")).unwrap();
    let storage = Storage::new(&state_root);
    let (snapshot, index) = bundle_fixture();

    let error = storage
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert!(!outside.join("session/snapshot.json").exists());
    assert!(!outside.join("session/results.json").exists());
    assert!(!outside.join("index.json").exists());
}

#[test]
#[cfg(unix)]
fn bundle_linked_state_root_fails_before_creating_lock_or_projection() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let linked_root = dir.path().join("linked-state");
    std::fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&target, &linked_root).unwrap();
    let storage = Storage::new(&linked_root);
    let (snapshot, index) = bundle_fixture();

    let error = storage
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert!(!target.join("workspace.json.lock").exists());
    assert!(!target.join("sessions").exists());
}

#[test]
#[cfg(unix)]
fn bundle_missing_state_root_beneath_link_fails_before_creating_target_data() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let linked_parent = dir.path().join("linked-parent");
    std::fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&target, &linked_parent).unwrap();
    let linked_root = linked_parent.join("new-state");
    let storage = Storage::new(&linked_root);
    let (snapshot, index) = bundle_fixture();

    let error = storage
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap_err();

    assert_eq!(error.code, "state_unreadable");
    assert!(!target.join("new-state").exists());
}

#[test]
#[cfg(windows)]
fn bundle_rejects_windows_junction_root_and_ancestor_before_target_mutation() {
    let direct = tempfile::tempdir().unwrap();
    let direct_target = direct.path().join("target");
    let linked_root = direct.path().join("linked-state");
    std::fs::create_dir_all(&direct_target).unwrap();
    create_dir_junction(&direct_target, &linked_root).unwrap();
    let (snapshot, index) = bundle_fixture();

    let direct_error = Storage::new(&linked_root)
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap_err();

    assert_eq!(direct_error.code, "state_unreadable");
    assert!(!direct_target.join("workspace.json.lock").exists());
    assert!(!direct_target.join("sessions").exists());

    let nested = tempfile::tempdir().unwrap();
    let nested_target = nested.path().join("target");
    let linked_parent = nested.path().join("linked-parent");
    std::fs::create_dir_all(&nested_target).unwrap();
    create_dir_junction(&nested_target, &linked_parent).unwrap();
    let missing_root = linked_parent.join("new-state");

    let nested_error = Storage::new(&missing_root)
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap_err();

    assert_eq!(nested_error.code, "state_unreadable");
    assert!(!nested_target.join("new-state").exists());
}

#[test]
fn bundle_oversized_preimage_fails_before_mutating_any_projection() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::new(dir.path());
    let (snapshot, index) = bundle_fixture();
    let snapshot_path = dir.path().join("sessions/session/snapshot.json");
    let results_path = dir.path().join("sessions/session/results.json");
    let index_path = dir.path().join("sessions/index.json");
    std::fs::create_dir_all(snapshot_path.parent().unwrap()).unwrap();
    std::fs::write(
        &snapshot_path,
        vec![b'x'; game_studio_backend::storage::MAX_EVENT_BYTES + 1],
    )
    .unwrap();
    std::fs::write(&results_path, b"results-before").unwrap();
    std::fs::write(&index_path, b"index-before").unwrap();

    let error = storage
        .persist_session_bundle(&snapshot, &[], &index)
        .unwrap_err();

    assert_eq!(error.code, "state_bounds");
    assert_eq!(
        std::fs::metadata(&snapshot_path).unwrap().len(),
        (game_studio_backend::storage::MAX_EVENT_BYTES + 1) as u64
    );
    assert_eq!(std::fs::read(&results_path).unwrap(), b"results-before");
    assert_eq!(std::fs::read(&index_path).unwrap(), b"index-before");
}
