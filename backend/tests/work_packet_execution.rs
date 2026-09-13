use game_studio_backend::backend::{
    CreateSessionRequest, CreateWorkPacketRequest, GameStudioBackend, RegisterProjectRequest,
    StartWorkPacketRequest, WorkPacketRequest,
};
use game_studio_backend::tool_broker::{
    CheckId, RunProjectCheckArgs, ToolCall, WriteProjectTextArgs,
};
use game_studio_backend::work_packet::{
    check_evidence_from_broker_command, ensure_packet_runtime_capability, ensure_packet_tool_scope,
    packet_scope_violations, validate_packet_start, PacketStatus, WorkPacket, WorkPacketScope,
};
use game_studio_backend::workspace::{ChangeKind, ChangeRecord};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn packet(runtime: &str) -> WorkPacket {
    WorkPacket::new(
        "packet-1",
        "project-1",
        "Fix reward",
        "Correct reward calculation",
        vec!["reward.py".into()],
        vec!["python_unittest".into()],
        runtime,
    )
}

#[test]
fn strict_packet_scope_allows_only_declared_files_and_checks() {
    let scope = WorkPacketScope::from_packet(&packet("openai-compatible")).unwrap();
    let allowed_write = ToolCall::WriteProjectText(WriteProjectTextArgs {
        path: "reward.py".into(),
        content: "def reward(level): return level * 10\n".into(),
        expected_sha256: Some("0".repeat(64)),
        create_only: None,
    });
    ensure_packet_tool_scope(&scope, &allowed_write).unwrap();

    let denied_write = ToolCall::WriteProjectText(WriteProjectTextArgs {
        path: "test_reward.py".into(),
        content: "pass\n".into(),
        expected_sha256: Some("0".repeat(64)),
        create_only: None,
    });
    let error = ensure_packet_tool_scope(&scope, &denied_write).unwrap_err();
    assert_eq!(error.code, "packet_scope_denied");

    ensure_packet_tool_scope(
        &scope,
        &ToolCall::RunProjectCheck(RunProjectCheckArgs {
            check_id: CheckId::PythonUnittest,
        }),
    )
    .unwrap();
    let error = ensure_packet_tool_scope(
        &scope,
        &ToolCall::RunProjectCheck(RunProjectCheckArgs {
            check_id: CheckId::CargoTestWorkspace,
        }),
    )
    .unwrap_err();
    assert_eq!(error.code, "packet_check_denied");
}

#[test]
fn runtime_capability_matches_the_packets_declared_scope_enforcement() {
    let codex = packet("codex-cli");
    ensure_packet_runtime_capability(&codex).unwrap();
    ensure_packet_runtime_capability(&packet("openai-compatible")).unwrap();
}

#[test]
fn coordinator_binds_revision_state_project_and_runtime_before_start() {
    let packet = packet("openai-compatible");
    validate_packet_start(
        &packet,
        packet.revision,
        &packet.project_id,
        &packet.runtime,
        &[PacketStatus::Draft],
    )
    .unwrap();
    assert_eq!(
        validate_packet_start(
            &packet,
            packet.revision + 1,
            &packet.project_id,
            &packet.runtime,
            &[PacketStatus::Draft],
        )
        .unwrap_err()
        .code,
        "packet_revision"
    );
    assert_eq!(
        validate_packet_start(
            &packet,
            packet.revision,
            "another-project",
            &packet.runtime,
            &[PacketStatus::Draft],
        )
        .unwrap_err()
        .code,
        "packet_binding"
    );
}

#[test]
fn backend_declares_codex_packets_as_project_root_sandboxed() {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    std::fs::create_dir_all(project.join("Assets")).unwrap();
    std::fs::create_dir_all(project.join("ProjectSettings")).unwrap();
    std::fs::write(
        project.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1",
    )
    .unwrap();
    std::fs::write(project.join("reward.py"), "def reward(level): return 0\n").unwrap();
    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let project = backend
        .register_project(RegisterProjectRequest {
            path: project.display().to_string(),
        })
        .unwrap();
    let packet = backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: project.id.clone(),
            title: "Fix reward".into(),
            prompt: "fix".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "codex-cli".into(),
        })
        .unwrap();
    let wire = serde_json::to_value(&packet).unwrap();
    assert_eq!(wire["scopeEnforcement"], "projectRootSandbox");
    ensure_packet_runtime_capability(&packet).unwrap();
}

#[test]
fn codex_packet_completion_can_be_verified_by_a_backend_owned_check() {
    let data = tempfile::tempdir().unwrap();
    let project_root = data.path().join("project");
    std::fs::create_dir_all(project_root.join("Assets")).unwrap();
    std::fs::create_dir_all(project_root.join("ProjectSettings")).unwrap();
    std::fs::create_dir_all(project_root.join("tests")).unwrap();
    std::fs::write(
        project_root.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1",
    )
    .unwrap();
    std::fs::write(
        project_root.join("reward.py"),
        "def reward(level): return level\n",
    )
    .unwrap();
    std::fs::write(
        project_root.join("tests/test_reward.py"),
        "import unittest\n\nclass RewardTest(unittest.TestCase):\n    def test_ok(self): self.assertEqual(1, 1)\n",
    )
    .unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&project_root)
        .status()
        .unwrap()
        .success());

    let mut backend = GameStudioBackend::open(data.path().join("state"), Arc::new(|_| {})).unwrap();
    backend.set_codex_adapter_for_tests(
        game_studio_backend::runtime::CodexCliAdapter::fixture_for_tests(),
    );
    let project = backend
        .register_project(RegisterProjectRequest {
            path: project_root.display().to_string(),
        })
        .unwrap();
    let session = backend
        .create_session(CreateSessionRequest {
            project_id: project.id.clone(),
            title: "Codex packet".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let packet = backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: project.id.clone(),
            title: "Verify reward".into(),
            prompt: "Inspect the reward implementation".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "codex-cli".into(),
        })
        .unwrap();
    let started = backend
        .start_work_packet(StartWorkPacketRequest {
            project_id: project.id.clone(),
            packet_id: packet.id.clone(),
            expected_revision: packet.revision,
            session_id: session.id.clone(),
            model: None,
            provider_id: None,
            credential: None,
            skill_ids: None,
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let completed = loop {
        let current = backend
            .get_work_packet(WorkPacketRequest {
                project_id: project.id.clone(),
                packet_id: packet.id.clone(),
            })
            .unwrap();
        if current.status == PacketStatus::Completed {
            break current;
        }
        if Instant::now() >= deadline {
            panic!("Codex packet did not complete: {:?}", current.status);
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    assert_eq!(started.session_id, session.id);
    let verified = backend
        .verify_work_packet(game_studio_backend::backend::VerifyWorkPacketRequest {
            project_id: project.id,
            packet_id: completed.id,
            expected_revision: completed.revision,
            session_id: session.id,
        })
        .unwrap();
    assert_eq!(verified.status, PacketStatus::Verified);
    assert_eq!(verified.evidence.len(), 1);
    assert_eq!(verified.evidence[0].exit_code, 0);
}

#[test]
fn codex_scope_verification_reports_every_changed_path_outside_the_contract() {
    let changes = vec![
        ChangeRecord {
            path: "reward.py".into(),
            kind: ChangeKind::ModifiedBySession,
            previous_path: None,
            diff: None,
        },
        ChangeRecord {
            path: "tests/test_reward.py".into(),
            kind: ChangeKind::AddedBySession,
            previous_path: None,
            diff: None,
        },
        ChangeRecord {
            path: "notes.txt".into(),
            kind: ChangeKind::PreExisting,
            previous_path: None,
            diff: None,
        },
    ];

    assert_eq!(
        packet_scope_violations(&packet("codex-cli"), &changes),
        ["tests/test_reward.py"]
    );
}

#[test]
fn only_backend_check_commands_create_packet_evidence() {
    let packet = packet("openai-compatible");
    let evidence = check_evidence_from_broker_command(
        &packet,
        "attempt-1",
        "run_project_check:\"python_unittest\"",
        0,
        "project-digest",
    )
    .unwrap()
    .unwrap();
    assert_eq!(evidence.check_id, "python_unittest");
    assert_eq!(evidence.input_digest, "project-digest");
    assert_eq!(evidence.exit_code, 0);

    assert!(check_evidence_from_broker_command(
        &packet,
        "attempt-1",
        "assistant_claimed_exit_0",
        0,
        "project-digest",
    )
    .unwrap()
    .is_none());
    let error = check_evidence_from_broker_command(
        &packet,
        "attempt-1",
        "run_project_check:\"cargo_test_workspace\"",
        0,
        "project-digest",
    )
    .unwrap_err();
    assert_eq!(error.code, "packet_check_denied");
}

#[test]
fn packet_creation_rejects_unknown_or_duplicate_contract_entries() {
    let data = tempfile::tempdir().unwrap();
    let project_root = data.path().join("project");
    std::fs::create_dir_all(project_root.join("Assets")).unwrap();
    std::fs::create_dir_all(project_root.join("ProjectSettings")).unwrap();
    std::fs::write(
        project_root.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1",
    )
    .unwrap();
    std::fs::write(
        project_root.join("reward.py"),
        "def reward(level): return level * 10\n",
    )
    .unwrap();
    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let project = backend
        .register_project(RegisterProjectRequest {
            path: project_root.display().to_string(),
        })
        .unwrap();

    let unknown = backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: project.id.clone(),
            title: "Fix reward".into(),
            prompt: "fix".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["unknown_check".into()],
            runtime: "openai-compatible".into(),
        })
        .unwrap_err();
    assert_eq!(unknown.code, "packet_check_invalid");

    let duplicate = backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: project.id,
            title: "Fix reward".into(),
            prompt: "fix".into(),
            allowed_paths: vec!["./reward.py".into(), "reward.py".into()],
            check_ids: vec!["python_unittest".into(), "python_unittest".into()],
            runtime: "openai-compatible".into(),
        })
        .unwrap_err();
    assert_eq!(duplicate.code, "packet_scope_invalid");
}
