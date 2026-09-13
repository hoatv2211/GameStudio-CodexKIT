use chrono::{Duration, TimeZone, Utc};
use game_studio_backend::tool_broker::{
    tool_schemas, ApprovalChoice, ApprovalDecision, ApprovalPoll, ApprovalResolution,
    ApprovalStore, CallDescriptor, PolicyDecision, RiskLevel, ToolBudget, ToolCall, ToolName,
    ToolPlan, ToolPlanInput, WriterLease, APPROVAL_TTL_SECONDS, MAX_TOOL_CALLS_PER_RESPONSE,
    MAX_TOOL_ROUNDS_PER_TASK,
};

fn plan(task_id: &str, project_id: &str, call_id: &str, name: &str, json: &str) -> ToolPlan {
    ToolPlan::try_from(ToolPlanInput {
        task_id: task_id.into(),
        session_id: "session-1".into(),
        project_id: project_id.into(),
        runtime: "openai-compatible".into(),
        call_id: call_id.into(),
        call: ToolCall::parse(name, json).unwrap(),
    })
    .unwrap()
}

fn approval_decision(
    pending: &game_studio_backend::tool_broker::PendingApproval,
    choice: ApprovalChoice,
) -> ApprovalDecision {
    ApprovalDecision {
        approval_id: pending.approval_id.clone(),
        task_id: pending.task_id.clone(),
        session_id: pending.session_id.clone(),
        project_id: pending.project_id.clone(),
        plan_digest: pending.plan_digest.clone(),
        revision: pending.revision,
        choice,
    }
}

#[test]
fn provider_catalog_is_closed_and_uses_strict_static_schemas() {
    let schemas = tool_schemas();
    let names: Vec<_> = schemas.iter().map(|schema| schema.function.name).collect();
    assert_eq!(
        names,
        [
            "list_project_files",
            "read_project_text",
            "write_project_text",
            "run_project_check"
        ]
    );
    assert!(schemas.iter().all(|schema| schema.kind == "function"));
    assert!(schemas.iter().all(|schema| {
        schema.function.parameters["additionalProperties"] == serde_json::json!(false)
    }));
    assert_eq!(
        schemas[2].function.parameters["oneOf"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    assert!(ToolCall::parse(
        "read_project_text",
        r#"{"path":"src/main.rs","unexpected":true}"#,
    )
    .is_err());
    assert!(ToolName::from_provider_name("execute").is_err());
    assert!(ToolCall::parse(
        "run_project_check",
        r#"{"checkId":"cargo test --workspace"}"#,
    )
    .is_err());
}

#[test]
fn strict_arguments_normalize_paths_and_enforce_write_concurrency_guards() {
    let parsed = ToolCall::parse(
        "list_project_files",
        r#"{"prefix":".\\src\\ui\\.","depth":3}"#,
    )
    .unwrap();
    assert_eq!(
        parsed,
        ToolCall::ListProjectFiles(game_studio_backend::tool_broker::ListProjectFilesArgs {
            prefix: Some("src/ui".into()),
            depth: Some(3),
        })
    );

    for invalid in [
        r#"{"path":"src/a.rs","content":"x"}"#,
        r#"{"path":"src/a.rs","content":"x","createOnly":false}"#,
        r#"{"path":"src/a.rs","content":"x","createOnly":true,"expectedSha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#,
        r#"{"path":"../a.rs","content":"x","createOnly":true}"#,
    ] {
        assert!(
            ToolCall::parse("write_project_text", invalid).is_err(),
            "accepted invalid arguments: {invalid}"
        );
    }

    let parsed = ToolCall::parse(
        "write_project_text",
        r#"{"path":"src\\a.rs","content":"x","expectedSha256":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}"#,
    )
    .unwrap();
    let ToolCall::WriteProjectText(arguments) = parsed else {
        panic!("wrong argument variant");
    };
    assert_eq!(arguments.path, "src/a.rs");
    assert_eq!(
        arguments.expected_sha256.as_deref(),
        Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
}

#[test]
fn policy_builds_normalized_sha256_bound_plans_and_risk_decisions() {
    let first = plan(
        "task-1",
        "project-1",
        "call-1",
        "write_project_text",
        r#"{"path":".\\src\\main.rs","content":"fn main() {}","createOnly":true}"#,
    );
    let equivalent = plan(
        "task-1",
        "project-1",
        "call-1",
        "write_project_text",
        r#"{"path":"src/main.rs","content":"fn main() {}","createOnly":true}"#,
    );
    assert_eq!(first.plan_digest, equivalent.plan_digest);
    assert_eq!(first.target_paths, ["src/main.rs"]);
    assert_eq!(first.risk, RiskLevel::High);
    assert_eq!(first.decision, PolicyDecision::RequireApproval);
    assert_eq!(first.plan_digest.len(), 64);
    assert!(first
        .plan_digest
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit()));

    let changed_task = plan(
        "task-2",
        "project-1",
        "call-1",
        "write_project_text",
        r#"{"path":"src/main.rs","content":"fn main() {}","createOnly":true}"#,
    );
    assert_ne!(first.plan_digest, changed_task.plan_digest);

    let list = plan(
        "task-1",
        "project-1",
        "call-2",
        "list_project_files",
        r#"{}"#,
    );
    assert_eq!(list.risk, RiskLevel::Low);
    assert_eq!(list.decision, PolicyDecision::AutoAllow);
}

#[test]
fn approvals_are_five_minute_one_shot_and_reject_unbound_decisions() {
    let now = Utc.with_ymd_and_hms(2026, 9, 9, 10, 0, 0).unwrap();
    let plan = plan(
        "task-1",
        "project-1",
        "call-1",
        "read_project_text",
        r#"{"path":"README.md"}"#,
    );
    let approvals = ApprovalStore::default();
    let pending = approvals.create(plan.clone(), now).unwrap();
    assert_eq!(
        pending.expires_at,
        now + Duration::seconds(APPROVAL_TTL_SECONDS)
    );

    for (field, expected_code) in [
        ("digest", "approval_digest_mismatch"),
        ("task", "approval_task_mismatch"),
        ("session", "approval_session_mismatch"),
        ("project", "approval_project_mismatch"),
        ("revision", "approval_revision_mismatch"),
    ] {
        let mut wrong = approval_decision(&pending, ApprovalChoice::Approve);
        match field {
            "digest" => wrong.plan_digest = "0".repeat(64),
            "task" => wrong.task_id = "task-2".into(),
            "session" => wrong.session_id = "session-2".into(),
            "project" => wrong.project_id = "project-2".into(),
            "revision" => wrong.revision += 1,
            _ => unreachable!(),
        }
        assert_eq!(
            approvals.respond(wrong, now).unwrap_err().code,
            expected_code
        );
    }

    approvals
        .respond(approval_decision(&pending, ApprovalChoice::Approve), now)
        .unwrap();
    assert_eq!(
        approvals.poll(&pending.approval_id, "task-1", now).unwrap(),
        ApprovalPoll::Resolved(ApprovalResolution::Approved(plan))
    );
    assert_eq!(
        approvals
            .poll(&pending.approval_id, "task-1", now)
            .unwrap_err()
            .code,
        "approval_replayed"
    );
    assert_eq!(
        approvals
            .respond(approval_decision(&pending, ApprovalChoice::Approve), now,)
            .unwrap_err()
            .code,
        "approval_replayed"
    );
}

#[test]
fn approvals_fail_closed_on_expiry_denial_and_cancellation() {
    let now = Utc.with_ymd_and_hms(2026, 9, 9, 10, 0, 0).unwrap();
    let make_plan = |task_id: &str, call_id: &str| {
        plan(
            task_id,
            "project-1",
            call_id,
            "run_project_check",
            r#"{"checkId":"git_status"}"#,
        )
    };
    let approvals = ApprovalStore::default();

    let expired = approvals.create(make_plan("expired", "c1"), now).unwrap();
    assert_eq!(
        approvals
            .respond(
                approval_decision(&expired, ApprovalChoice::Approve),
                expired.expires_at,
            )
            .unwrap_err()
            .code,
        "approval_expired"
    );

    let denied_plan = make_plan("denied", "c2");
    let denied = approvals.create(denied_plan.clone(), now).unwrap();
    approvals
        .respond(approval_decision(&denied, ApprovalChoice::Deny), now)
        .unwrap();
    assert_eq!(
        approvals.poll(&denied.approval_id, "denied", now).unwrap(),
        ApprovalPoll::Resolved(ApprovalResolution::Denied(denied_plan))
    );

    let cancelled = approvals.create(make_plan("cancelled", "c3"), now).unwrap();
    approvals.cancel("cancelled");
    assert_eq!(
        approvals
            .respond(approval_decision(&cancelled, ApprovalChoice::Approve), now,)
            .unwrap_err()
            .code,
        "task_cancelled"
    );

    let cancelled_after_response = approvals
        .create(make_plan("cancelled-late", "c4"), now)
        .unwrap();
    approvals
        .respond(
            approval_decision(&cancelled_after_response, ApprovalChoice::Approve),
            now,
        )
        .unwrap();
    approvals.cancel("cancelled-late");
    assert_eq!(
        approvals
            .poll(&cancelled_after_response.approval_id, "cancelled-late", now,)
            .unwrap_err()
            .code,
        "task_cancelled"
    );

    let expired_after_response = approvals
        .create(make_plan("expired-late", "c5"), now)
        .unwrap();
    approvals
        .respond(
            approval_decision(&expired_after_response, ApprovalChoice::Approve),
            expired_after_response.expires_at - Duration::seconds(1),
        )
        .unwrap();
    assert_eq!(
        approvals
            .poll(
                &expired_after_response.approval_id,
                "expired-late",
                expired_after_response.expires_at,
            )
            .unwrap_err()
            .code,
        "approval_expired"
    );
}

#[test]
fn approval_store_rejects_plan_state_changed_after_digest_creation() {
    let now = Utc.with_ymd_and_hms(2026, 9, 9, 10, 0, 0).unwrap();
    let mut changed = plan(
        "task-drift",
        "project-1",
        "call-drift",
        "read_project_text",
        r#"{"path":"README.md"}"#,
    );
    changed.target_paths = vec!["src/other.rs".into()];

    let approvals = ApprovalStore::default();
    assert_eq!(
        approvals.create(changed, now).unwrap_err().code,
        "tool_plan_digest_mismatch"
    );
}

#[test]
fn cancelled_and_terminal_tasks_reject_late_approval_creation() {
    let now = Utc.with_ymd_and_hms(2026, 9, 9, 10, 0, 0).unwrap();
    let approvals = ApprovalStore::default();

    approvals.cancel("cancelled-before-create");
    assert_eq!(
        approvals
            .create(
                plan(
                    "cancelled-before-create",
                    "project-1",
                    "call-cancelled",
                    "read_project_text",
                    r#"{"path":"README.md"}"#,
                ),
                now,
            )
            .unwrap_err()
            .code,
        "task_cancelled"
    );

    approvals.terminate("terminal-before-create");
    assert_eq!(
        approvals
            .create(
                plan(
                    "terminal-before-create",
                    "project-1",
                    "call-terminal",
                    "read_project_text",
                    r#"{"path":"README.md"}"#,
                ),
                now,
            )
            .unwrap_err()
            .code,
        "task_terminal"
    );
}

#[test]
fn call_budget_enforces_response_round_order_duplicate_and_cancellation_limits() {
    let mut budget = ToolBudget::default();
    let ordered = [
        CallDescriptor::new(1, "call-b"),
        CallDescriptor::new(0, "call-a"),
    ];
    budget.begin_round(&ordered).unwrap();
    assert_eq!(
        budget.begin_call("call-b").unwrap_err().code,
        "tool_call_out_of_order"
    );
    budget.begin_call("call-a").unwrap();
    assert_eq!(
        budget.begin_call("call-b").unwrap_err().code,
        "tool_call_in_progress"
    );
    budget.finish_call("call-a").unwrap();
    budget.begin_call("call-b").unwrap();
    budget.finish_call("call-b").unwrap();
    budget.finish_round().unwrap();

    assert_eq!(
        ToolBudget::default()
            .begin_round(&[
                CallDescriptor::new(0, "a"),
                CallDescriptor::new(1, "b"),
                CallDescriptor::new(2, "c"),
                CallDescriptor::new(3, "d"),
                CallDescriptor::new(4, "e"),
            ])
            .unwrap_err()
            .code,
        "tool_response_budget_exhausted"
    );
    assert_eq!(MAX_TOOL_CALLS_PER_RESPONSE, 4);

    for round in 1..MAX_TOOL_ROUNDS_PER_TASK {
        let call_id = format!("round-{round}");
        budget
            .begin_round(&[CallDescriptor::new(0, &call_id)])
            .unwrap();
        budget.begin_call(&call_id).unwrap();
        budget.finish_call(&call_id).unwrap();
        budget.finish_round().unwrap();
    }
    assert_eq!(
        budget
            .begin_round(&[CallDescriptor::new(0, "round-overflow")])
            .unwrap_err()
            .code,
        "tool_round_budget_exhausted"
    );

    let mut duplicate = ToolBudget::default();
    assert_eq!(
        duplicate
            .begin_round(&[
                CallDescriptor::new(0, "same"),
                CallDescriptor::new(1, "same"),
            ])
            .unwrap_err()
            .code,
        "tool_call_duplicate_id"
    );
    assert_eq!(
        duplicate
            .begin_round(&[CallDescriptor::new(0, "a"), CallDescriptor::new(0, "b"),])
            .unwrap_err()
            .code,
        "tool_call_duplicate_index"
    );
    duplicate.cancel();
    assert_eq!(
        duplicate
            .begin_round(&[CallDescriptor::new(0, "after-cancel")])
            .unwrap_err()
            .code,
        "task_cancelled"
    );
}

#[test]
fn call_budget_allows_only_one_project_check_per_task() {
    let mut budget = ToolBudget::default();
    budget.claim_check().unwrap();
    assert_eq!(
        budget.claim_check().unwrap_err().code,
        "tool_check_budget_exhausted"
    );
}

#[test]
fn writer_leases_are_exclusive_per_project_and_released_per_task() {
    let mut leases = WriterLease::default();
    leases.acquire("project-1", "task-1").unwrap();
    leases.acquire("project-1", "task-1").unwrap();
    assert_eq!(
        leases.acquire("project-1", "task-2").unwrap_err().code,
        "project_writer_busy"
    );
    leases.acquire("project-2", "task-2").unwrap();
    leases.release_task("task-1");
    leases.acquire("project-1", "task-2").unwrap();
    assert_eq!(leases.owner("project-1"), Some("task-2"));
}
