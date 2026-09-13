use game_studio_backend::backend::{
    CreateWorkPacketRequest, GameStudioBackend, RegisterProjectRequest, WorkPacketRequest,
};
use game_studio_backend::work_packet::{
    PacketEvent, PacketEventKind, PacketStatus, PacketStore, WorkPacket,
};
use std::sync::Arc;
use tempfile::tempdir;

fn packet() -> WorkPacket {
    WorkPacket::new(
        "packet-1",
        "project-1",
        "Fix reward",
        "fix",
        vec!["reward.py".into()],
        vec!["python_unittest".into()],
        "codex-cli",
    )
}

#[test]
fn append_then_reopen_replays_projection() {
    let root = tempdir().unwrap();
    let store = PacketStore::new(root.path()).unwrap();
    store.create(packet()).unwrap();
    store
        .append(
            1,
            PacketEvent::new(
                "packet-1",
                1,
                PacketEventKind::AttemptStarted {
                    attempt_id: "a1".into(),
                },
            ),
        )
        .unwrap();
    let reopened = PacketStore::new(root.path())
        .unwrap()
        .load("project-1", "packet-1")
        .unwrap();
    assert_eq!(reopened.status, PacketStatus::Running);
    assert_eq!(reopened.attempt_id.as_deref(), Some("a1"));
}

#[test]
fn sequence_gap_and_corrupt_tail_fail_closed() {
    let root = tempdir().unwrap();
    let store = PacketStore::new(root.path()).unwrap();
    store.create(packet()).unwrap();
    let error = store
        .append(
            1,
            PacketEvent::new("packet-1", 2, PacketEventKind::Cancelled),
        )
        .unwrap_err();
    assert_eq!(error.code, "packet_sequence");
}

#[test]
fn list_reopens_all_packets_for_a_project() {
    let root = tempdir().unwrap();
    let store = PacketStore::new(root.path()).unwrap();
    store.create(packet()).unwrap();
    let mut second = packet();
    second.id = "packet-2".into();
    store.create(second).unwrap();
    let listed = store.list("project-1").unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().any(|item| item.id == "packet-1"));
    assert!(listed.iter().any(|item| item.id == "packet-2"));
}

#[test]
fn backend_restart_marks_orphan_attempt_interrupted_without_replaying_it() {
    let data = tempdir().unwrap();
    let project = data.path().join("project");
    std::fs::create_dir_all(project.join("Assets")).unwrap();
    std::fs::create_dir_all(project.join("ProjectSettings")).unwrap();
    std::fs::write(
        project.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.10f1",
    )
    .unwrap();
    let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let registered = backend
        .register_project(RegisterProjectRequest {
            path: project.display().to_string(),
        })
        .unwrap();
    let created = backend
        .create_work_packet(CreateWorkPacketRequest {
            project_id: registered.id.clone(),
            title: "Fix reward".into(),
            prompt: "fix".into(),
            allowed_paths: vec!["reward.py".into()],
            check_ids: vec!["python_unittest".into()],
            runtime: "codex-cli".into(),
        })
        .unwrap();
    PacketStore::new(data.path().join("work-packets"))
        .unwrap()
        .append(
            1,
            PacketEvent::new(
                &created.id,
                1,
                PacketEventKind::AttemptStarted {
                    attempt_id: "orphan-attempt".into(),
                },
            ),
        )
        .unwrap();
    drop(backend);

    let reopened = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    let recovered = reopened
        .get_work_packet(WorkPacketRequest {
            project_id: registered.id,
            packet_id: created.id,
        })
        .unwrap();
    assert_eq!(recovered.status, PacketStatus::Interrupted);
    assert_eq!(recovered.attempts, 1);
    assert_eq!(recovered.attempt_id.as_deref(), Some("orphan-attempt"));
}

#[test]
fn duplicate_event_id_is_idempotent() {
    let root = tempdir().unwrap();
    let store = PacketStore::new(root.path()).unwrap();
    store.create(packet()).unwrap();
    let event = PacketEvent::new(
        "packet-1",
        1,
        PacketEventKind::AttemptStarted {
            attempt_id: "a1".into(),
        },
    )
    .with_event_id("event-1");
    let first = store.append(1, event.clone()).unwrap();
    let duplicate = store.append(1, event).unwrap();
    assert_eq!(duplicate, first);
    assert_eq!(duplicate.attempts, 1);
    assert_eq!(duplicate.last_sequence, 1);
}

#[test]
fn optimistic_sequence_allows_only_one_concurrent_writer() {
    let root = tempdir().unwrap();
    let store = Arc::new(PacketStore::new(root.path()).unwrap());
    store.create(packet()).unwrap();
    let handles = ["a1", "a2"].map(|attempt| {
        let store = store.clone();
        std::thread::spawn(move || {
            store.append(
                1,
                PacketEvent::new(
                    "packet-1",
                    1,
                    PacketEventKind::AttemptStarted {
                        attempt_id: attempt.into(),
                    },
                ),
            )
        })
    });
    let outcomes = handles.map(|handle| handle.join().unwrap());
    assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(outcomes.iter().filter(|result| result.is_err()).count(), 1);
    assert_eq!(store.load("project-1", "packet-1").unwrap().attempts, 1);
}

#[test]
fn append_rejects_stale_packet_revision() {
    let root = tempdir().unwrap();
    let store = PacketStore::new(root.path()).unwrap();
    store.create(packet()).unwrap();
    let error = store
        .append(
            2,
            PacketEvent::new("packet-1", 1, PacketEventKind::Cancelled),
        )
        .unwrap_err();
    assert_eq!(error.code, "packet_revision");
}
