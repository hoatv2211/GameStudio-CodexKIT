use game_studio_backend::backend::{
    BackendHealthSource, GameStudioBackend, HealthAvailability, PolicyHealthCode, QueueState,
    StorageHealthCode,
};
use game_studio_backend::state::ProviderInput;
use std::sync::Arc;

#[test]
fn healthy_snapshot_is_backend_authoritative_and_redacted() {
    let data = tempfile::tempdir().unwrap();
    let backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();

    let health = backend.get_backend_health().unwrap();

    assert_eq!(health.source, BackendHealthSource::Native);
    assert!(chrono::DateTime::parse_from_rfc3339(&health.observed_at).is_ok());
    assert_eq!(health.storage.status, HealthAvailability::Ready);
    assert_eq!(health.storage.code, StorageHealthCode::StorageReady);
    assert_eq!(health.storage.schema_version, Some(2));
    assert_eq!(
        serde_json::to_value(&health.storage).unwrap()["ownerLock"],
        "held"
    );
    assert_eq!(health.queue.state, QueueState::Idle);
    assert_eq!(health.queue.active_task_count, Some(0));
    assert_eq!(health.queue.queued_count, Some(0));
    assert_eq!(health.queue.running_count, Some(0));
    assert_eq!(health.queue.waiting_input_count, Some(0));
    assert_eq!(health.queue.waiting_approval_count, Some(0));
    assert_eq!(health.queue.interrupted_count, Some(0));
    assert_eq!(health.policy.status, HealthAvailability::Ready);
    assert_eq!(health.policy.code, PolicyHealthCode::PolicyReady);
    assert_eq!(health.policy.mode.as_deref(), Some("governed_developer"));
    assert_eq!(health.provider_configured, Some(false));
    let runtimes = serde_json::to_value(&health.runtimes).unwrap();
    let codex = &runtimes[0];
    assert_eq!(codex["id"], "codex-cli");
    assert_eq!(codex["toolsAvailable"], true);
    assert!(matches!(
        codex["status"].as_str(),
        Some("ready") | Some("unavailable")
    ));
    assert!(matches!(
        codex["code"].as_str(),
        Some("runtime_ready")
            | Some("runtime_unavailable")
            | Some("runtime_probe_failed")
            | Some("runtime_probe_timeout")
            | Some("runtime_probe_unrecognized")
    ));
    assert_eq!(
        &runtimes[1],
        &serde_json::json!({
            "id": "openai-compatible",
            "status": "unverified",
            "code": "provider_not_probed",
            "toolsAvailable": true
        })
    );
    assert_eq!(
        &runtimes[2],
        &serde_json::json!({
            "id": "hermes",
            "status": "unavailable",
            "code": "runtime_unavailable",
            "toolsAvailable": false
        })
    );

    let serialized = serde_json::to_string(&health).unwrap();
    for forbidden in [
        data.path().to_string_lossy().as_ref(),
        "secret-value",
        "workspace.json",
        "baseUrl",
        "model",
        "sessionId",
        "taskId",
    ] {
        assert!(!serialized.contains(forbidden), "leaked {forbidden}");
    }
}

#[test]
fn corrupt_workspace_maps_to_safe_limited_health() {
    let data = tempfile::tempdir().unwrap();
    let backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let private_path = "private-path-sentinel";
    std::fs::write(
        data.path().join("workspace.json"),
        format!("not-json-{private_path}").as_bytes(),
    )
    .unwrap();

    let health = backend.get_backend_health().unwrap();

    assert_eq!(health.storage.status, HealthAvailability::Limited);
    assert_eq!(health.storage.code, StorageHealthCode::StorageCorrupt);
    assert_eq!(health.policy.status, HealthAvailability::Unavailable);
    assert_eq!(health.policy.code, PolicyHealthCode::PolicyUnavailable);
    assert_eq!(health.provider_configured, None);
    assert!(!serde_json::to_string(&health)
        .unwrap()
        .contains(private_path));
}

#[cfg(unix)]
#[test]
fn linked_workspace_is_unreadable_and_does_not_leak_external_content() {
    use std::os::unix::fs::symlink;

    let data = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let sentinel = "external-provider-sentinel";
    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    backend
        .save_provider(ProviderInput {
            name: sentinel.into(),
            base_url: "https://provider-sentinel.example/v1".into(),
            model: "model-sentinel".into(),
            protocol: "openai-compatible".into(),
        })
        .unwrap();
    let workspace = data.path().join("workspace.json");
    let outside_workspace = outside.path().join("workspace.json");
    std::fs::copy(&workspace, &outside_workspace).unwrap();
    let copied_workspace: game_studio_backend::state::Workspace =
        serde_json::from_slice(&std::fs::read(&outside_workspace).unwrap()).unwrap();
    // This is the valid provider-configured document the previous direct read accepted as ready.
    assert_eq!(copied_workspace.schema_version, 2);
    assert_eq!(copied_workspace.providers.len(), 1);
    std::fs::remove_file(&workspace).unwrap();
    symlink(&outside_workspace, &workspace).unwrap();

    let health = backend.get_backend_health().unwrap();

    assert_eq!(health.storage.status, HealthAvailability::Limited);
    assert_eq!(health.storage.code, StorageHealthCode::StorageUnreadable);
    assert_eq!(health.policy.status, HealthAvailability::Unavailable);
    assert_eq!(health.policy.code, PolicyHealthCode::PolicyUnavailable);
    assert_eq!(health.provider_configured, None);
    let serialized = serde_json::to_string(&health).unwrap();
    assert!(!serialized.contains(sentinel));
    assert!(!serialized.contains(outside.path().to_string_lossy().as_ref()));
}

#[test]
fn provider_configuration_is_projected_as_boolean_only() {
    let data = tempfile::tempdir().unwrap();
    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let hostile_name = "provider-name-sentinel";
    let hostile_endpoint = "https://provider-endpoint-sentinel.example/v1";
    let hostile_model = "provider-model-sentinel";
    backend
        .save_provider(ProviderInput {
            name: hostile_name.into(),
            base_url: hostile_endpoint.into(),
            model: hostile_model.into(),
            protocol: "openai-compatible".into(),
        })
        .unwrap();

    let health = backend.get_backend_health().unwrap();

    assert_eq!(health.provider_configured, Some(true));
    let serialized = serde_json::to_string(&health).unwrap();
    for forbidden in [hostile_name, hostile_endpoint, hostile_model] {
        assert!(!serialized.contains(forbidden), "leaked {forbidden}");
    }
    std::fs::write(data.path().join("workspace.json"), b"broken-workspace").unwrap();

    let health = backend.get_backend_health().unwrap();

    assert_eq!(health.provider_configured, None);
    let serialized = serde_json::to_string(&health).unwrap();
    for forbidden in [hostile_name, hostile_endpoint, hostile_model] {
        assert!(!serialized.contains(forbidden), "leaked {forbidden}");
    }
}
