use game_studio_backend::backend::GameStudioBackend;
use game_studio_backend::expert_roles::load_expert_roles;
use std::path::Path;
use std::sync::Arc;

#[cfg(unix)]
fn create_dir_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn create_dir_link(target: &Path, link: &Path) -> std::io::Result<()> {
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

fn fixture_root(registry: &str, role_files: &[&str]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("registry")).unwrap();
    std::fs::create_dir_all(root.path().join("agents")).unwrap();
    std::fs::write(root.path().join("registry/agent-roles.yaml"), registry).unwrap();
    for role_file in role_files {
        std::fs::write(
            root.path().join("agents").join(role_file),
            "name = 'private-definition'\ndeveloper_instructions = '''never expose this body'''\n",
        )
        .unwrap();
    }
    root
}

#[test]
fn canonical_catalog_projects_safe_localized_roles_deterministically() {
    let state = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let backend =
        GameStudioBackend::open_with_catalog_root(state.path(), root, Arc::new(|_| {})).unwrap();

    let roles = backend.list_expert_roles().unwrap();
    assert!(roles.len() >= 20);
    let ids: Vec<_> = roles.iter().map(|role| role.id.as_str()).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    assert_eq!(ids, sorted);
    assert!(!ids.contains(&"codexkit-maintainer"));
    assert!(roles.iter().all(|role| {
        !role.id.is_empty()
            && !role.name.is_empty()
            && !role.description.is_empty()
            && !role.domain_tags.is_empty()
            && !role.supported_engines.is_empty()
            && role.locale_text.contains_key("en-US")
            && role.locale_text.contains_key("vi-VN")
    }));

    let unity = roles
        .iter()
        .find(|role| role.id == "unity-csharp-client")
        .unwrap();
    assert_eq!(unity.availability, "available");
    assert!(unity
        .supported_engines
        .iter()
        .any(|engine| engine == "unity"));
    assert_ne!(
        unity.locale_text["en-US"].description,
        unity.locale_text["vi-VN"].description
    );

    let encoded = serde_json::to_string(&roles).unwrap();
    assert!(!encoded.contains("developer_instructions"));
    assert!(!encoded.contains("never expose this body"));
}

#[test]
fn missing_in_root_definition_is_unavailable_without_reading_role_body() {
    let root = fixture_root(
        "schema_version: 1\nagent_roles:\n  - id: investigator\n    path: agents/investigator.toml\n    description: Read-only discovery.\n    sandbox_mode: read-only\n    reasoning_effort: high\n",
        &[],
    );

    let roles = load_expert_roles(root.path()).unwrap();
    assert_eq!(roles.len(), 1);
    assert_eq!(roles[0].availability, "unavailable");
    assert_eq!(roles[0].name, "Investigator");
}

#[test]
fn missing_agents_directory_projects_role_as_unavailable() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("registry")).unwrap();
    std::fs::write(
        root.path().join("registry/agent-roles.yaml"),
        "schema_version: 1\nagent_roles:\n  - id: investigator\n    path: agents/investigator.toml\n    description: Read-only discovery.\n    sandbox_mode: read-only\n    reasoning_effort: high\n",
    )
    .unwrap();

    let roles = load_expert_roles(root.path()).unwrap();

    assert_eq!(roles.len(), 1);
    assert_eq!(roles[0].availability, "unavailable");
}

#[test]
fn catalog_root_beneath_reparse_ancestor_is_rejected_without_reading_roles() {
    let container = tempfile::tempdir().unwrap();
    let target_parent = container.path().join("target-parent");
    let catalog = target_parent.join("catalog");
    std::fs::create_dir_all(catalog.join("registry")).unwrap();
    std::fs::create_dir_all(catalog.join("agents")).unwrap();
    std::fs::write(
        catalog.join("registry/agent-roles.yaml"),
        "schema_version: 1\nagent_roles:\n  - id: investigator\n    path: agents/investigator.toml\n    description: Read-only discovery.\n    sandbox_mode: read-only\n    reasoning_effort: high\n",
    )
    .unwrap();
    let role_path = catalog.join("agents/investigator.toml");
    let role_body = b"developer_instructions = '''private body'''\n";
    std::fs::write(&role_path, role_body).unwrap();
    let linked_parent = container.path().join("linked-parent");
    create_dir_link(&target_parent, &linked_parent).unwrap();

    let error = load_expert_roles(&linked_parent.join("catalog")).unwrap_err();

    assert_eq!(error.code, "role_catalog_invalid");
    assert_eq!(std::fs::read(role_path).unwrap(), role_body);
}

#[test]
fn rejects_duplicate_ids_unknown_fields_and_non_agent_paths() {
    let duplicate = fixture_root(
        "schema_version: 1\nagent_roles:\n  - id: investigator\n    path: agents/investigator.toml\n    description: One.\n    sandbox_mode: read-only\n    reasoning_effort: high\n  - id: investigator\n    path: agents/second.toml\n    description: Two.\n    sandbox_mode: read-only\n    reasoning_effort: high\n",
        &["investigator.toml", "second.toml"],
    );
    assert_eq!(
        load_expert_roles(duplicate.path()).unwrap_err().code,
        "role_catalog_invalid"
    );

    let unknown = fixture_root(
        "schema_version: 1\nagent_roles:\n  - id: investigator\n    path: agents/investigator.toml\n    description: One.\n    sandbox_mode: read-only\n    reasoning_effort: high\n    credential: forbidden\n",
        &["investigator.toml"],
    );
    assert_eq!(
        load_expert_roles(unknown.path()).unwrap_err().code,
        "role_catalog_invalid"
    );

    for path in [
        "../outside.toml",
        ".research/role.toml",
        "agents/../outside.toml",
    ] {
        let registry = format!(
            "schema_version: 1\nagent_roles:\n  - id: investigator\n    path: {path}\n    description: One.\n    sandbox_mode: read-only\n    reasoning_effort: high\n"
        );
        let root = fixture_root(&registry, &[]);
        assert_eq!(
            load_expert_roles(root.path()).unwrap_err().code,
            "role_catalog_invalid",
            "unsafe role path was accepted: {path}"
        );
    }
}

#[test]
fn rejects_wrong_schema_and_oversized_registry_without_mutating_source() {
    let wrong = fixture_root("schema_version: 2\nagent_roles: []\n", &[]);
    let wrong_path = wrong.path().join("registry/agent-roles.yaml");
    let wrong_before = std::fs::read(&wrong_path).unwrap();
    assert_eq!(
        load_expert_roles(wrong.path()).unwrap_err().code,
        "role_catalog_invalid"
    );
    assert_eq!(std::fs::read(wrong_path).unwrap(), wrong_before);

    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("registry")).unwrap();
    let path = root.path().join("registry/agent-roles.yaml");
    let bytes = vec![b'x'; 512 * 1024 + 1];
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(
        load_expert_roles(root.path()).unwrap_err().code,
        "role_catalog_invalid"
    );
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn backend_requires_explicit_catalog_root_for_expert_roles() {
    let state = tempfile::tempdir().unwrap();
    let backend = GameStudioBackend::open(state.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        backend.list_expert_roles().unwrap_err().code,
        "role_catalog_unavailable"
    );
}
