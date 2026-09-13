use game_studio_backend::backend::{GameStudioBackend, RegisterProjectRequest};
use game_studio_backend::milestones::{
    Milestone, PacketStatus, PlanRequest, SavePlanRequest, WorkPacket,
};
use std::sync::Arc;

fn fixture() -> (tempfile::TempDir, GameStudioBackend, String) {
    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("fixture-project");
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
    let record = backend
        .register_project(RegisterProjectRequest {
            path: project.display().to_string(),
        })
        .unwrap();
    (data, backend, record.id)
}
fn request(project: &str, revision: u64) -> SavePlanRequest {
    SavePlanRequest {
        project_id: project.into(),
        expected_revision: revision,
        milestones: vec![Milestone {
            id: "milestone-1".into(),
            title: "Playable slice".into(),
            packets: vec![WorkPacket {
                id: "packet-1".into(),
                title: "Movement".into(),
                acceptance: "Movement tests pass".into(),
                status: PacketStatus::Planned,
            }],
        }],
    }
}
#[test]
fn milestone_command_contract_is_registered() {
    let host = include_str!("../../app/src-tauri/src/lib.rs");
    assert!(host.contains("get_milestone_plan,"));
    assert!(host.contains("save_milestone_plan,"));
}
#[test]
fn persists_across_restart_and_rejects_stale_revision() {
    let (data, backend, id) = fixture();
    assert_eq!(
        backend
            .get_milestone_plan(PlanRequest {
                project_id: id.clone()
            })
            .unwrap()
            .revision,
        0
    );
    let saved = backend.save_milestone_plan(request(&id, 0)).unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(
        backend
            .save_milestone_plan(request(&id, 0))
            .unwrap_err()
            .code,
        "milestone_conflict"
    );
    drop(backend);
    let backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        backend
            .get_milestone_plan(PlanRequest {
                project_id: id.clone()
            })
            .unwrap(),
        saved
    );
    let mut next = request(&id, 1);
    next.milestones[0].packets[0].status = PacketStatus::Done;
    let next = backend.save_milestone_plan(next).unwrap();
    assert_eq!(next.revision, 2);
    assert_eq!(
        backend.list_sessions().unwrap().len(),
        0,
        "planning must not launch work"
    );
}
#[test]
fn invalid_fields_duplicates_and_bounds_preserve_disk() {
    let (data, backend, id) = fixture();
    backend.save_milestone_plan(request(&id, 0)).unwrap();
    let path = data.path().join("milestones").join(format!("{id}.json"));
    let before = std::fs::read(&path).unwrap();
    for case in 0..6 {
        let mut bad = request(&id, 1);
        match case {
            0 => bad.milestones[0].title = " ".into(),
            1 => bad.milestones[0].packets[0].id = "milestone-1".into(),
            2 => bad.milestones[0].packets[0].acceptance = "x".repeat(2001),
            3 => bad.milestones[0].id = "../escape".into(),
            4 => bad.milestones = vec![bad.milestones[0].clone(); 51],
            _ => bad.milestones[0].packets = vec![bad.milestones[0].packets[0].clone(); 51],
        }
        assert_eq!(
            backend.save_milestone_plan(bad).unwrap_err().code,
            "milestone_invalid"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}
#[test]
fn corrupt_file_is_never_reset_or_overwritten() {
    let (data, backend, id) = fixture();
    backend.save_milestone_plan(request(&id, 0)).unwrap();
    let path = data.path().join("milestones").join(format!("{id}.json"));
    std::fs::write(&path, b"corrupt original").unwrap();
    assert_eq!(
        backend
            .get_milestone_plan(PlanRequest {
                project_id: id.clone()
            })
            .unwrap_err()
            .code,
        "state_corrupt"
    );
    assert!(backend.save_milestone_plan(request(&id, 0)).is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"corrupt original");
}
#[test]
fn unregistered_projects_and_unknown_wire_fields_are_rejected() {
    let (_data, backend, _) = fixture();
    assert_eq!(
        backend
            .save_milestone_plan(request("../outside", 0))
            .unwrap_err()
            .code,
        "project_missing"
    );
    assert!(serde_json::from_value::<SavePlanRequest>(serde_json::json!({"projectId":"p", "expectedRevision":0,"milestones":[],"runtime":"execute"})).is_err());
}
#[test]
fn failed_write_does_not_advance_revision() {
    let (data, backend, id) = fixture();
    let dir = data.path().join("milestones");
    std::fs::write(&dir, b"not a directory").unwrap();
    assert!(backend.save_milestone_plan(request(&id, 0)).is_err());
    assert_eq!(std::fs::read(&dir).unwrap(), b"not a directory");
    std::fs::remove_file(&dir).unwrap();
    assert_eq!(
        backend
            .save_milestone_plan(request(&id, 0))
            .unwrap()
            .revision,
        1
    );
}
