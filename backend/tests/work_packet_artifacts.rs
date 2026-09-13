use game_studio_backend::backend::{
    CreateSessionRequest, CreateWorkPacketRequest, GameStudioBackend, ReadPacketArtifactRequest,
    RegisterProjectRequest,
};
use game_studio_backend::model::TaskStatus;
use game_studio_backend::storage::Storage;
use game_studio_backend::work_packet::{PacketEvent, PacketEventKind, PacketStore};
use game_studio_backend::workspace::ResultRecord;
use sha2::{Digest, Sha256};
use std::sync::Arc;

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

struct ArtifactFixture {
    _data: tempfile::TempDir,
    project_id: String,
    packet_id: String,
    session_id: String,
    project: std::path::PathBuf,
    backend: GameStudioBackend,
}

fn fixture() -> ArtifactFixture {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("project");
    std::fs::create_dir_all(project.join("Assets")).unwrap();
    std::fs::create_dir_all(project.join("ProjectSettings")).unwrap();
    std::fs::create_dir_all(project.join("evidence")).unwrap();
    std::fs::write(
        project.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1",
    )
    .unwrap();
    std::fs::write(
        project.join("reward.py"),
        "def reward(level): return level * 10\n",
    )
    .unwrap();
    let report = b"2 tests passed\n";
    let binary = b"\0\x01\x02";
    let large = vec![b'a'; game_studio_backend::workspace::MAX_TEXT_BYTES + 32];
    std::fs::write(project.join("evidence/report.txt"), report).unwrap();
    std::fs::write(project.join("evidence/result.bin"), binary).unwrap();
    std::fs::write(project.join("evidence/large.txt"), &large).unwrap();

    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let registered = backend
        .register_project(RegisterProjectRequest {
            path: project.display().to_string(),
        })
        .unwrap();
    let session = backend
        .create_session(CreateSessionRequest {
            project_id: registered.id.clone(),
            title: "Artifact attempt".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
        })
        .unwrap();
    let packet = backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: registered.id.clone(),
            title: "Fix reward".into(),
            prompt: "fix".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "codex-cli".into(),
        })
        .unwrap();
    drop(backend);

    PacketStore::new(data.path().join("work-packets"))
        .unwrap()
        .append(
            packet.revision,
            PacketEvent::new(
                &packet.id,
                1,
                PacketEventKind::AttemptStarted {
                    attempt_id: "artifact-attempt".into(),
                },
            ),
        )
        .unwrap();

    let storage = Storage::new(data.path());
    let mut snapshot = storage.read_session_snapshot(&session.id).unwrap();
    snapshot.status = TaskStatus::Interrupted;
    snapshot.active_task_id = Some("artifact-attempt".into());
    storage.write_session_snapshot(&snapshot).unwrap();
    let mut index = storage.read_session_index().unwrap();
    let metadata = index
        .sessions
        .iter_mut()
        .find(|item| item.id == session.id)
        .unwrap();
    metadata.status = TaskStatus::Interrupted;
    storage.write_session_index(&index).unwrap();
    storage
        .write_session_results(
            &session.id,
            &[
                ResultRecord::new("check", 0, 12, "ok", Some("evidence/report.txt".into()))
                    .with_artifact_sha256(Some(sha256(report))),
                ResultRecord::new("binary", 0, 2, "ok", Some("evidence/result.bin".into()))
                    .with_artifact_sha256(Some(sha256(binary))),
                ResultRecord::new("large", 0, 3, "ok", Some("evidence/large.txt".into()))
                    .with_artifact_sha256(Some(sha256(&large))),
            ],
        )
        .unwrap();

    let backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    ArtifactFixture {
        _data: data,
        project_id: registered.id,
        packet_id: packet.id,
        session_id: session.id,
        project,
        backend,
    }
}

fn request(fixture: &ArtifactFixture, artifact_path: &str) -> ReadPacketArtifactRequest {
    ReadPacketArtifactRequest {
        project_id: fixture.project_id.clone(),
        packet_id: fixture.packet_id.clone(),
        session_id: fixture.session_id.clone(),
        artifact_path: artifact_path.into(),
    }
}

#[test]
fn recorded_utf8_binary_and_large_artifacts_have_bounded_previews() {
    let fixture = fixture();
    let text = fixture
        .backend
        .read_packet_artifact(request(&fixture, "evidence/report.txt"))
        .unwrap();
    assert_eq!(text.text, "2 tests passed\n");
    assert!(!text.binary && !text.truncated);

    let binary = fixture
        .backend
        .read_packet_artifact(request(&fixture, "evidence/result.bin"))
        .unwrap();
    assert!(binary.binary);

    let large = fixture
        .backend
        .read_packet_artifact(request(&fixture, "evidence/large.txt"))
        .unwrap();
    assert!(large.truncated);
    assert_eq!(
        large.text.len(),
        game_studio_backend::workspace::MAX_TEXT_BYTES
    );
}

#[test]
fn unrecorded_and_changed_artifacts_fail_closed() {
    let fixture = fixture();
    let unrecorded = fixture
        .backend
        .read_packet_artifact(request(&fixture, "reward.py"))
        .unwrap_err();
    assert_eq!(unrecorded.code, "artifact_not_recorded");

    std::fs::write(fixture.project.join("evidence/report.txt"), "changed\n").unwrap();
    let stale = fixture
        .backend
        .read_packet_artifact(request(&fixture, "evidence/report.txt"))
        .unwrap_err();
    assert_eq!(stale.code, "artifact_stale");
}
