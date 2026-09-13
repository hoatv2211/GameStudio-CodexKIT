use game_studio_backend::work_packet::{
    reduce_packet, CheckEvidence, PacketEvent, PacketEventKind, PacketStatus, WorkPacket,
};

fn packet() -> WorkPacket {
    WorkPacket::new(
        "packet-1",
        "project-1",
        "Fix reward",
        "Correct reward calculation",
        vec!["reward.py".into()],
        vec!["python_unittest".into()],
        "provider",
    )
}

#[test]
fn packet_status_wire_format_matches_frontend_and_reads_legacy_snapshots() {
    let mut waiting = packet();
    waiting.status = PacketStatus::WaitingApproval;
    let serialized = serde_json::to_value(&waiting).unwrap();
    assert_eq!(serialized["status"], "waitingApproval");

    let mut legacy = serialized;
    legacy["status"] = serde_json::Value::String("waiting_approval".into());
    let recovered: WorkPacket = serde_json::from_value(legacy).unwrap();
    assert_eq!(recovered.status, PacketStatus::WaitingApproval);
}

#[test]
fn scope_violation_blocks_completion_and_preserves_review_paths() {
    let started = reduce_packet(
        &packet(),
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-1".into(),
            },
        ),
    )
    .unwrap();
    let event: PacketEvent = serde_json::from_value(serde_json::json!({
        "eventId": "scope-event",
        "packetId": "packet-1",
        "sequence": 2,
        "kind": {
            "type": "scopeViolated",
            "paths": ["tests/changed_by_codex.py"]
        }
    }))
    .unwrap();
    let blocked = reduce_packet(&started, event).unwrap();

    assert_eq!(blocked.status, PacketStatus::Blocked);
    assert_eq!(blocked.reason_code, "scope_violated");
    assert_eq!(
        serde_json::to_value(&blocked).unwrap()["scopeViolations"],
        serde_json::json!(["tests/changed_by_codex.py"])
    );
    assert_eq!(
        reduce_packet(
            &blocked,
            PacketEvent::new(
                "packet-1",
                3,
                PacketEventKind::AttemptEnded {
                    success: true,
                    input_digest: None,
                },
            ),
        )
        .unwrap_err()
        .code,
        "packet_terminal_attempt"
    );
}

#[test]
fn completed_attempt_accepts_scope_validation_outcomes() {
    let completed = reduce_packet(
        &reduce_packet(
            &packet(),
            PacketEvent::new(
                "packet-1",
                1,
                PacketEventKind::AttemptStarted {
                    attempt_id: "attempt-1".into(),
                },
            ),
        )
        .unwrap(),
        PacketEvent::new(
            "packet-1",
            2,
            PacketEventKind::AttemptEnded {
                success: true,
                input_digest: Some("project-digest".into()),
            },
        ),
    )
    .unwrap();
    assert_eq!(completed.status, PacketStatus::Completed);

    let blocked = reduce_packet(
        &completed,
        PacketEvent::new(
            "packet-1",
            3,
            PacketEventKind::ScopeViolated {
                paths: vec!["tests/changed_by_codex.py".into()],
            },
        ),
    )
    .unwrap();
    assert_eq!(blocked.status, PacketStatus::Blocked);
    assert_eq!(blocked.reason_code, "scope_violated");

    let completed_again = reduce_packet(
        &reduce_packet(
            &packet(),
            PacketEvent::new(
                "packet-1",
                1,
                PacketEventKind::AttemptStarted {
                    attempt_id: "attempt-1".into(),
                },
            ),
        )
        .unwrap(),
        PacketEvent::new(
            "packet-1",
            2,
            PacketEventKind::AttemptEnded {
                success: true,
                input_digest: Some("project-digest".into()),
            },
        ),
    )
    .unwrap();
    let validation_blocked = reduce_packet(
        &completed_again,
        PacketEvent::new("packet-1", 3, PacketEventKind::ScopeValidationFailed),
    )
    .unwrap();
    assert_eq!(validation_blocked.status, PacketStatus::Blocked);
    assert_eq!(validation_blocked.reason_code, "scope_validation_failed");
}

#[test]
fn assistant_completion_alone_does_not_verify_packet() {
    let started = reduce_packet(
        &packet(),
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-1".into(),
            },
        ),
    )
    .unwrap();
    let value = reduce_packet(
        &started,
        PacketEvent::new(
            "packet-1",
            2,
            PacketEventKind::AttemptEnded {
                success: true,
                input_digest: Some("project-digest".into()),
            },
        ),
    )
    .unwrap();
    assert_ne!(value.status, PacketStatus::Verified);
}

#[test]
fn required_check_must_be_fresh_and_successful_before_verify() {
    let started = reduce_packet(
        &packet(),
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-1".into(),
            },
        ),
    )
    .unwrap();
    let completed = reduce_packet(
        &started,
        PacketEvent::new(
            "packet-1",
            2,
            PacketEventKind::AttemptEnded {
                success: true,
                input_digest: Some("project-digest".into()),
            },
        ),
    )
    .unwrap();
    assert_ne!(completed.status, PacketStatus::Verified);

    let checked = reduce_packet(
        &completed,
        PacketEvent::new(
            "packet-1",
            3,
            PacketEventKind::CheckObserved(CheckEvidence::success(
                "packet-1",
                "attempt-1",
                "python_unittest",
                "project-digest",
            )),
        ),
    )
    .unwrap();
    assert_eq!(checked.status, PacketStatus::Verified);
}

#[test]
fn successful_check_observed_before_runtime_completion_verifies_on_terminal_event() {
    let started = reduce_packet(
        &packet(),
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-1".into(),
            },
        ),
    )
    .unwrap();
    let checked = reduce_packet(
        &started,
        PacketEvent::new(
            "packet-1",
            2,
            PacketEventKind::CheckObserved(CheckEvidence::success(
                "packet-1",
                "attempt-1",
                "python_unittest",
                "project-digest",
            )),
        ),
    )
    .unwrap();
    assert_eq!(checked.status, PacketStatus::Running);

    let terminal = reduce_packet(
        &checked,
        PacketEvent::new(
            "packet-1",
            3,
            PacketEventKind::AttemptEnded {
                success: true,
                input_digest: Some("project-digest".into()),
            },
        ),
    )
    .unwrap();
    assert_eq!(terminal.status, PacketStatus::Verified);
}

#[test]
fn failed_check_and_revision_mismatch_fail_closed() {
    let started = reduce_packet(
        &packet(),
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-1".into(),
            },
        ),
    )
    .unwrap();
    let failed = reduce_packet(
        &started,
        PacketEvent::new(
            "packet-1",
            2,
            PacketEventKind::CheckObserved(CheckEvidence::failure(
                "packet-1",
                "attempt-1",
                "python_unittest",
                "project-digest",
                1,
            )),
        ),
    )
    .unwrap();
    assert_eq!(failed.status, PacketStatus::Failed);

    let error = reduce_packet(
        &failed,
        PacketEvent::new(
            "packet-1",
            3,
            PacketEventKind::AttemptEnded {
                success: true,
                input_digest: Some("project-digest".into()),
            },
        ),
    )
    .unwrap_err();
    assert_eq!(error.code, "packet_terminal_attempt");
}

#[test]
fn denied_approval_fails_attempt_and_rejects_late_runtime_success() {
    let started = reduce_packet(
        &packet(),
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-1".into(),
            },
        ),
    )
    .unwrap();
    let waiting = reduce_packet(
        &started,
        PacketEvent::new("packet-1", 2, PacketEventKind::WaitingApproval),
    )
    .unwrap();
    let denied = reduce_packet(
        &waiting,
        PacketEvent::new("packet-1", 3, PacketEventKind::ApprovalDenied),
    )
    .unwrap();
    assert_eq!(denied.status, PacketStatus::Failed);
    assert_eq!(denied.reason_code, "approval_denied");
    assert_eq!(
        reduce_packet(
            &denied,
            PacketEvent::new(
                "packet-1",
                4,
                PacketEventKind::AttemptEnded {
                    success: true,
                    input_digest: None
                },
            ),
        )
        .unwrap_err()
        .code,
        "packet_terminal_attempt"
    );
}

#[test]
fn cancelled_packet_rejects_late_success() {
    let started = reduce_packet(
        &packet(),
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-1".into(),
            },
        ),
    )
    .unwrap();
    let cancelled = reduce_packet(
        &started,
        PacketEvent::new("packet-1", 2, PacketEventKind::Cancelled),
    )
    .unwrap();
    let error = reduce_packet(
        &cancelled,
        PacketEvent::new(
            "packet-1",
            3,
            PacketEventKind::AttemptEnded {
                success: true,
                input_digest: Some("project-digest".into()),
            },
        ),
    )
    .unwrap_err();
    assert_eq!(error.code, "packet_terminal");
    assert_eq!(cancelled.reason_code, "cancelled");
}

#[test]
fn waiting_states_resume_only_from_the_matching_active_attempt() {
    let started = reduce_packet(
        &packet(),
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-1".into(),
            },
        ),
    )
    .unwrap();
    let waiting = reduce_packet(
        &started,
        PacketEvent::new("packet-1", 2, PacketEventKind::WaitingApproval),
    )
    .unwrap();
    assert_eq!(waiting.status, PacketStatus::WaitingApproval);
    assert_eq!(waiting.reason_code, "waiting_approval");
    let resumed = reduce_packet(
        &waiting,
        PacketEvent::new("packet-1", 3, PacketEventKind::Resumed),
    )
    .unwrap();
    assert_eq!(resumed.status, PacketStatus::Running);
    assert_eq!(resumed.reason_code, "attempt_running");

    let error = reduce_packet(
        &resumed,
        PacketEvent::new("packet-1", 4, PacketEventKind::Resumed),
    )
    .unwrap_err();
    assert_eq!(error.code, "packet_state");
}

#[test]
fn terminal_digest_drift_keeps_completed_attempt_unverified() {
    let started = reduce_packet(
        &packet(),
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-1".into(),
            },
        ),
    )
    .unwrap();
    let checked = reduce_packet(
        &started,
        PacketEvent::new(
            "packet-1",
            2,
            PacketEventKind::CheckObserved(CheckEvidence::success(
                "packet-1",
                "attempt-1",
                "python_unittest",
                "digest-before",
            )),
        ),
    )
    .unwrap();
    let terminal = reduce_packet(
        &checked,
        PacketEvent::new(
            "packet-1",
            3,
            PacketEventKind::AttemptEnded {
                success: true,
                input_digest: Some("digest-after".into()),
            },
        ),
    )
    .unwrap();
    assert_eq!(terminal.status, PacketStatus::Completed);
    assert_eq!(terminal.reason_code, "checks_stale");
}

#[test]
fn revision_invalidation_clears_evidence_before_retry() {
    let mut completed = packet();
    completed.status = PacketStatus::Completed;
    completed.reason_code = "checks_missing".into();
    completed.attempt_id = Some("attempt-1".into());
    completed.attempts = 1;
    completed.evidence.push(CheckEvidence::success(
        "packet-1",
        "attempt-1",
        "python_unittest",
        "digest-before",
    ));
    let invalidated = reduce_packet(
        &completed,
        PacketEvent::new(
            "packet-1",
            1,
            PacketEventKind::RevisionInvalidated { revision: 1 },
        ),
    )
    .unwrap();
    assert_eq!(invalidated.revision, 2);
    assert!(invalidated.evidence.is_empty());
    assert_eq!(invalidated.status, PacketStatus::Ready);

    let retried = reduce_packet(
        &invalidated,
        PacketEvent::new(
            "packet-1",
            2,
            PacketEventKind::AttemptStarted {
                attempt_id: "attempt-2".into(),
            },
        ),
    )
    .unwrap();
    assert_eq!(retried.attempts, 2);
    assert_eq!(retried.attempt_id.as_deref(), Some("attempt-2"));
}
