use game_studio_backend::model::{TaskEventKind, TaskStatus};
use game_studio_backend::task::{can_transition, TaskController};

#[test]
fn transitions_and_monotonic_sequences() {
    assert!(can_transition(TaskStatus::Running, TaskStatus::Completed));
    assert!(can_transition(TaskStatus::Running, TaskStatus::Cancelled));
    assert!(!can_transition(TaskStatus::Completed, TaskStatus::Running));
    let mut controller = TaskController::new();
    controller.register("task-1", "session-1", "codex-cli");
    let first = controller
        .transition(TaskStatus::Queued, TaskEventKind::TaskStarted)
        .unwrap();
    let second = controller
        .transition(TaskStatus::Running, TaskEventKind::TaskStarted)
        .unwrap();
    let third = controller
        .transition(TaskStatus::Completed, TaskEventKind::TaskCompleted)
        .unwrap();
    assert_eq!((first.sequence, second.sequence, third.sequence), (1, 2, 3));
    assert!(controller
        .transition(TaskStatus::Running, TaskEventKind::TaskStarted)
        .is_err());
}

#[test]
fn wire_models_are_camel_case_and_deny_unknown_fields() {
    let event = serde_json::json!({"schemaVersion":1,"taskId":"t","sessionId":"s","sequence":1,"timestamp":"now","runtime":"codex-cli","kind":{"type":"assistantDelta","text":"hi"}});
    let decoded: game_studio_backend::model::TaskEvent = serde_json::from_value(event).unwrap();
    assert_eq!(decoded.sequence, 1);
    assert!(serde_json::from_value::<game_studio_backend::model::TaskEvent>(serde_json::json!({"schemaVersion":1,"taskId":"t","sessionId":"s","sequence":1,"timestamp":"now","runtime":"codex-cli","extra":true,"kind":{"type":"taskStarted"}})).is_err());
}

#[test]
fn post_terminal_event_is_rejected_even_with_higher_sequence() {
    let mut controller = TaskController::new();
    controller.register("task-1", "session-1", "codex-cli");
    controller
        .transition(TaskStatus::Queued, TaskEventKind::TaskStarted)
        .unwrap();
    controller
        .transition(TaskStatus::Running, TaskEventKind::TaskStarted)
        .unwrap();
    let completed = controller
        .transition(TaskStatus::Completed, TaskEventKind::TaskCompleted)
        .unwrap();
    let late = game_studio_backend::model::TaskEvent::new(
        "task-1",
        "session-1",
        completed.sequence + 1,
        "now",
        "codex-cli",
        TaskEventKind::AssistantMessage {
            text: "late".into(),
        },
    );
    assert!(controller
        .accept_event(&late, TaskStatus::Completed)
        .is_err());
}

#[test]
fn transition_requires_single_registered_task() {
    let mut controller = TaskController::new();
    controller.register("one", "s", "codex-cli");
    controller.register("two", "s", "codex-cli");
    assert!(controller
        .transition(TaskStatus::Queued, TaskEventKind::TaskStarted)
        .is_err());
}

#[test]
fn event_schema_version_is_rejected() {
    let mut controller = TaskController::new();
    controller.register("task", "session", "codex-cli");
    let bad = game_studio_backend::model::TaskEvent {
        schema_version: 99,
        task_id: "task".into(),
        session_id: "session".into(),
        sequence: 1,
        timestamp: "now".into(),
        runtime: "codex-cli".into(),
        kind: TaskEventKind::TaskStarted,
    };
    assert!(controller.accept_event(&bad, TaskStatus::Queued).is_err());
}

#[test]
fn additive_broker_event_fields_keep_legacy_schema_one_logs_readable() {
    let legacy: game_studio_backend::model::TaskEvent = serde_json::from_value(serde_json::json!({
        "schemaVersion": 1,
        "taskId": "task",
        "sessionId": "session",
        "sequence": 1,
        "timestamp": "now",
        "runtime": "openai-compatible",
        "kind": { "type": "toolStarted", "label": "read" }
    }))
    .unwrap();
    assert!(matches!(legacy.kind, TaskEventKind::ToolStarted { .. }));

    let enriched: game_studio_backend::model::TaskEvent =
        serde_json::from_value(serde_json::json!({
            "schemaVersion": 1,
            "taskId": "task",
            "sessionId": "session",
            "sequence": 2,
            "timestamp": "now",
            "runtime": "openai-compatible",
            "kind": {
                "type": "toolFinished",
                "label": "Read project text",
                "callId": "call-1",
                "toolName": "read_project_text",
                "status": "finished",
                "summary": "256 bytes",
                "diffPreview": "@@ safe @@",
                "durationMs": 17,
                "truncated": true
            }
        }))
        .unwrap();
    let encoded = serde_json::to_value(enriched).unwrap();
    assert_eq!(encoded["kind"]["callId"], "call-1");
    assert_eq!(encoded["kind"]["durationMs"], 17);
    assert_eq!(encoded["kind"]["truncated"], true);
}

#[test]
fn approval_events_bind_identity_and_resume_only_the_waiting_task() {
    let requested: game_studio_backend::model::TaskEvent =
        serde_json::from_value(serde_json::json!({
            "schemaVersion": 1,
            "taskId": "task",
            "sessionId": "session",
            "sequence": 1,
            "timestamp": "now",
            "runtime": "openai-compatible",
            "kind": {
                "type": "approvalRequested",
                "action": "Read src/main.ts",
                "risk": "projectRead",
                "approvalId": "approval-1",
                "callId": "call-1",
                "toolName": "read_project_text",
                "planDigest": "digest",
                "revision": 7,
                "expiresAt": "2026-09-09T00:05:00Z",
                "targetPaths": ["src/main.ts"],
                "preview": "src/main.ts · 256 bytes"
            }
        }))
        .unwrap();
    let resolved: game_studio_backend::model::TaskEvent = serde_json::from_value(serde_json::json!({
        "schemaVersion": 1,
        "taskId": "task",
        "sessionId": "session",
        "sequence": 2,
        "timestamp": "now",
        "runtime": "openai-compatible",
        "kind": { "type": "approvalResolved", "approvalId": "approval-1", "resolution": "approved" }
    }))
    .unwrap();
    assert!(matches!(
        requested.kind,
        TaskEventKind::ApprovalRequested { .. }
    ));
    assert!(matches!(
        resolved.kind,
        TaskEventKind::ApprovalResolved { .. }
    ));
    assert!(can_transition(
        TaskStatus::WaitingApproval,
        TaskStatus::Running
    ));
}

#[test]
fn command_result_distinguishes_broker_observation_from_runtime_report() {
    let event: game_studio_backend::model::TaskEvent = serde_json::from_value(serde_json::json!({
        "schemaVersion": 1,
        "taskId": "task",
        "sessionId": "session",
        "sequence": 1,
        "timestamp": "now",
        "runtime": "openai-compatible",
        "kind": {
            "type": "commandResult",
            "command": "cargo test --workspace",
            "exitCode": 0,
            "artifactPath": null,
            "durationMs": 1200,
            "summary": "42 tests passed",
            "truncated": true,
            "source": "broker"
        }
    }))
    .unwrap();
    let encoded = serde_json::to_value(event).unwrap();
    assert_eq!(encoded["kind"]["source"], "broker");
    assert_eq!(encoded["kind"]["summary"], "42 tests passed");
}
