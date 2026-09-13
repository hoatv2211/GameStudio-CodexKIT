use game_studio_backend::backend::GameStudioBackend;
use game_studio_backend::skill_catalog::{
    compose_runtime_prompt, load_selected_skill_context, load_skill_catalog,
};
use std::path::Path;
use std::sync::Arc;

#[test]
fn lists_canonical_catalog_with_deterministic_entries() {
    let state = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let backend =
        GameStudioBackend::open_with_catalog_root(state.path(), root, Arc::new(|_| {})).unwrap();

    let entries = backend
        .list_skill_catalog()
        .expect("canonical catalog should load");
    assert!(!entries.is_empty());
    let ids: Vec<_> = entries.iter().map(|entry| entry.id.as_str()).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    assert_eq!(ids, sorted);
    assert!(ids
        .iter()
        .all(|id| *id != "codexkit-repository-maintenance"));
    assert!(entries.iter().all(|entry| !entry.name.trim().is_empty()));
    assert!(entries.iter().all(|entry| {
        let english = &entry.locale_text["en-US"];
        let vietnamese = &entry.locale_text["vi-VN"];
        !vietnamese.name.trim().is_empty()
            && !vietnamese.description.trim().is_empty()
            && vietnamese.name != english.name
            && vietnamese.description != english.description
    }));
    let encoded = serde_json::to_value(&entries[0]).unwrap();
    assert!(encoded.get("localeText").is_some());
    assert!(encoded.get("description").is_some());
}

#[test]
fn backend_requires_an_explicit_catalog_root() {
    let state = tempfile::tempdir().unwrap();
    let backend = GameStudioBackend::open(state.path(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        backend.list_skill_catalog().unwrap_err().code,
        "skill_catalog_unavailable"
    );
}

fn fixture_root(registry: &str, skill: Option<&str>) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("registry")).unwrap();
    std::fs::create_dir_all(root.path().join("skills/demo-skill")).unwrap();
    std::fs::write(root.path().join("registry/capabilities.yaml"), registry).unwrap();
    if let Some(skill) = skill {
        std::fs::write(root.path().join("skills/demo-skill/SKILL.md"), skill).unwrap();
    }
    root
}

#[test]
fn rejects_missing_frontmatter_with_stable_error() {
    let root = fixture_root(
        "capabilities:\n  - id: demo-skill\n    path: skills/demo-skill/SKILL.md\n    risk_level: read-only\n    maturity: beta\n",
        Some("# no frontmatter\n"),
    );
    let error = load_skill_catalog(root.path()).unwrap_err();
    assert_eq!(error.code, "skill_catalog_invalid");
}

#[test]
fn filters_internal_and_non_root_registry_paths() {
    let root = fixture_root(
        "capabilities:\n  - id: demo-skill\n    path: skills/demo-skill/SKILL.md\n    risk_level: read-only\n    maturity: beta\n  - id: codexkit-repository-maintenance\n    path: .agents/skills/codexkit-repository-maintenance/SKILL.md\n    risk_level: read-only\n    maturity: beta\n  - id: external\n    path: .research/external/SKILL.md\n    risk_level: read-only\n    maturity: beta\n",
        Some("---\nname: demo-skill\ndescription: Use when testing the catalog.\nmetadata:\n  studio:\n    risk_level: read-only\n    maturity: beta\n---\n"),
    );
    let entries = load_skill_catalog(root.path()).unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<Vec<_>>(),
        vec!["demo-skill"]
    );
}

#[test]
fn rejects_oversized_skill_file() {
    let root = fixture_root(
        "capabilities:\n  - id: demo-skill\n    path: skills/demo-skill/SKILL.md\n    risk_level: read-only\n    maturity: beta\n",
        Some(&format!("---\n{}", "x".repeat(256 * 1024))),
    );
    let error = load_skill_catalog(root.path()).unwrap_err();
    assert_eq!(error.code, "skill_catalog_invalid");
}

#[test]
fn rejects_duplicate_registry_ids() {
    let root = fixture_root(
        "capabilities:\n  - id: demo-skill\n    path: skills/demo-skill/SKILL.md\n    risk_level: read-only\n    maturity: beta\n  - id: demo-skill\n    path: skills/demo-skill/SKILL.md\n    risk_level: read-only\n    maturity: beta\n",
        Some("---\nname: demo-skill\ndescription: Use when testing the catalog.\nmetadata:\n  studio:\n    risk_level: read-only\n    maturity: beta\n---\nInstructions stay backend-owned.\n"),
    );
    let error = load_skill_catalog(root.path()).unwrap_err();
    assert_eq!(error.code, "skill_catalog_invalid");
}

#[test]
fn selected_skill_context_is_bounded_validated_and_backend_owned() {
    let root = fixture_root(
        "capabilities:\n  - id: demo-skill\n    path: skills/demo-skill/SKILL.md\n    risk_level: read-only\n    maturity: beta\n",
        Some("---\nname: demo-skill\ndescription: Use when testing the catalog.\nmetadata:\n  studio:\n    risk_level: read-only\n    maturity: beta\n---\n# Demo\nFollow the canonical workflow.\n"),
    );
    let selected = load_selected_skill_context(root.path(), &["demo-skill".into()])
        .expect("selected skill should resolve");
    assert!(selected.contains("demo-skill"));
    assert!(selected.contains("Follow the canonical workflow."));

    let unknown = load_selected_skill_context(root.path(), &["missing-skill".into()]).unwrap_err();
    assert_eq!(unknown.code, "skill_selection_invalid");
    let duplicate =
        load_selected_skill_context(root.path(), &["demo-skill".into(), "demo-skill".into()])
            .unwrap_err();
    assert_eq!(duplicate.code, "skill_selection_invalid");

    let too_many = load_selected_skill_context(
        root.path(),
        &(0..9)
            .map(|index| format!("skill-{index}"))
            .collect::<Vec<_>>(),
    )
    .unwrap_err();
    assert_eq!(too_many.code, "skill_selection_invalid");
}

#[test]
fn rejects_selected_context_that_exceeds_the_aggregate_bound() {
    let oversized_body = format!(
        "---\nname: demo-skill\ndescription: Use when testing the catalog.\nmetadata:\n  studio:\n    risk_level: read-only\n    maturity: beta\n---\n{}",
        "x".repeat(128 * 1024)
    );
    let root = fixture_root(
        "capabilities:\n  - id: demo-skill\n    path: skills/demo-skill/SKILL.md\n    risk_level: read-only\n    maturity: beta\n",
        Some(&oversized_body),
    );

    let error = load_selected_skill_context(root.path(), &["demo-skill".into()]).unwrap_err();
    assert_eq!(error.code, "skill_selection_invalid");
}

#[test]
fn composes_backend_owned_context_without_rewriting_the_user_request() {
    let user_prompt = "Review combat balance exactly as written.";
    let selected_context = "## Skill: demo-skill\n\nCanonical instructions.";
    let runtime_prompt = compose_runtime_prompt(user_prompt, selected_context).unwrap();

    assert!(runtime_prompt.starts_with(selected_context));
    assert!(runtime_prompt.ends_with(user_prompt));
    assert_eq!(user_prompt, "Review combat balance exactly as written.");

    let error = compose_runtime_prompt(&"u".repeat(256 * 1024), selected_context).unwrap_err();
    assert_eq!(error.code, "skill_selection_invalid");
}

#[test]
fn rejects_catalog_file_links_when_the_platform_can_create_one() {
    let root = fixture_root(
        "capabilities:\n  - id: demo-skill\n    path: skills/demo-skill/SKILL.md\n    risk_level: read-only\n    maturity: beta\n",
        None,
    );
    let outside = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(
        outside.path(),
        "---\nname: demo-skill\ndescription: Use when testing the catalog.\nmetadata:\n  studio:\n    risk_level: read-only\n    maturity: beta\n---\n",
    )
    .unwrap();
    let link = root.path().join("skills/demo-skill/SKILL.md");

    #[cfg(windows)]
    let created = std::os::windows::fs::symlink_file(outside.path(), &link);
    #[cfg(unix)]
    let created = std::os::unix::fs::symlink(outside.path(), &link);

    if created.is_err() {
        // Windows hosts without Developer Mode cannot create the fixture. The
        // source still uses reparse-aware metadata; live link evidence remains BLOCKED.
        return;
    }
    let error = load_skill_catalog(root.path()).unwrap_err();
    assert_eq!(error.code, "skill_catalog_invalid");
}
