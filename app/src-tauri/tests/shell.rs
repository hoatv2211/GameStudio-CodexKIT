#[test]
fn blocking_work_is_offloaded_from_calling_thread() {
    let caller = std::thread::current().id();
    let worker = tauri::async_runtime::block_on(game_studio_desktop_lib::offload(move || {
        std::thread::current().id()
    }))
    .unwrap();
    assert_ne!(caller, worker);
}

#[test]
fn slow_shared_operation_does_not_block_a_control_operation() {
    use game_studio_desktop_lib::HostAccess;
    use std::sync::{mpsc, Arc};
    use std::time::Duration;

    let access = Arc::new(HostAccess::new(()));
    let (slow_started_tx, slow_started_rx) = mpsc::channel();
    let (release_slow_tx, release_slow_rx) = mpsc::channel();
    let slow_access = Arc::clone(&access);
    let slow = std::thread::spawn(move || {
        let _guard = slow_access.read().unwrap();
        slow_started_tx.send(()).unwrap();
        release_slow_rx.recv().unwrap();
    });
    slow_started_rx.recv().unwrap();

    let (control_done_tx, control_done_rx) = mpsc::channel();
    let control_access = Arc::clone(&access);
    let control = std::thread::spawn(move || {
        let _guard = control_access.read().unwrap();
        control_done_tx.send(()).unwrap();
    });

    control_done_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("cancel/approval-class shared access must not wait for a slow probe");
    release_slow_tx.send(()).unwrap();
    slow.join().unwrap();
    control.join().unwrap();
}

#[test]
fn host_registers_only_typed_desktop_commands() {
    let source =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    let registered: Vec<_> = source
        .split(".invoke_handler(tauri::generate_handler![")
        .nth(1)
        .expect("typed handler registration")
        .split("])")
        .next()
        .expect("handler terminator")
        .split(',')
        .map(str::trim)
        .filter(|command| !command.is_empty())
        .collect();
    assert_eq!(
        registered,
        [
            "load_workspace",
            "get_milestone_plan",
            "save_milestone_plan",
            "update_settings",
            "save_provider",
            "add_idea",
            "register_project",
            "probe_provider",
            "probe_mcp",
            "list_runtimes",
            "get_backend_health",
            "list_skill_catalog",
            "list_expert_roles",
            "list_scheduled_tasks",
            "create_scheduled_task",
            "update_scheduled_task",
            "cancel_scheduled_task",
            "create_session",
            "update_session",
            "fork_session",
            "delete_session",
            "create_work_packet",
            "get_work_packet",
            "list_work_packets",
            "start_work_packet",
            "retry_work_packet",
            "verify_work_packet",
            "read_packet_artifact",
            "list_sessions",
            "start_task",
            "cancel_task",
            "send_session_turn",
            "respond_tool_approval",
            "list_project_files",
            "read_project_file",
            "get_session_changes",
            "get_session_results",
        ]
    );
}

#[test]
fn setup_keeps_backend_open_failure_degraded() {
    let source =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    assert!(source.contains("backend: HostAccess<Result<GameStudioBackend, AppError>>"));
    assert!(source.contains("shared_request_command!(cancel_task"));
    assert!(source.contains("shared_request_command!(respond_tool_approval"));
    assert!(!source.contains("WorkspaceStore"));
    assert!(source.contains("game-studio://task-event"));
    for generic in [
        "fn execute(",
        "fn read_path(",
        "fn write_path(",
        "fn fetch_url(",
    ] {
        assert!(!source.contains(generic));
    }
}

#[test]
fn packaged_catalog_resources_keep_the_backend_owned_layout() {
    let config: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json")).unwrap(),
    )
    .unwrap();
    let resources = config["bundle"]["resources"].as_object().unwrap();

    assert_eq!(
        resources["../../registry/capabilities.yaml"],
        "catalog/registry/capabilities.yaml"
    );
    assert_eq!(resources["../../skills/"], "catalog/skills/");
    assert_eq!(
        resources["../../registry/agent-roles.yaml"],
        "catalog/registry/agent-roles.yaml"
    );
    assert_eq!(resources["../../agents/"], "catalog/agents/");
}

#[test]
fn catalog_root_is_resolved_below_the_resource_directory() {
    let resources = tempfile::tempdir().unwrap();
    assert_eq!(
        game_studio_desktop_lib::catalog_root_from_resource_dir(resources.path()),
        resources.path().join("catalog")
    );
}

#[test]
fn native_shell_registers_the_folder_dialog_plugin() {
    let source =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    assert!(source.contains("tauri_plugin_dialog::init()"));

    let capability = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/capabilities/default.json"
    ))
    .unwrap();
    assert!(capability.contains("dialog:allow-open"));
}

#[test]
fn native_fixture_can_select_an_isolated_data_root() {
    let source =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    assert!(source.contains("GAME_STUDIO_APP_DATA_DIR"));
    assert!(source.contains("data_root_override"));
}
