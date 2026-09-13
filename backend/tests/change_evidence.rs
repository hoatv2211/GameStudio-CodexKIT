use game_studio_backend::policy::WorkspacePolicy;
use game_studio_backend::workspace::{result_from_command_in_root, ChangeCollector, ResultRecord};

fn git(root: &std::path::Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn init_repo(root: &std::path::Path) {
    git(root, &["init"]);
    git(root, &["config", "user.email", "test@example.invalid"]);
    git(root, &["config", "user.name", "Test"]);
}

fn change_value(
    changes: &[game_studio_backend::workspace::ChangeRecord],
    path: &str,
) -> serde_json::Value {
    serde_json::to_value(
        changes
            .iter()
            .find(|change| change.path == path)
            .unwrap_or_else(|| panic!("missing change for {path}")),
    )
    .unwrap()
}

#[test]
fn classifies_preexisting_dirty_and_session_changes_without_fake_pass() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("tracked.txt"), b"clean").unwrap();
    git(dir.path(), &["add", "tracked.txt"]);
    git(dir.path(), &["commit", "-m", "tracked baseline"]);
    std::fs::write(dir.path().join("tracked.txt"), b"dirty before session").unwrap();
    std::fs::write(dir.path().join("dirty.txt"), b"before").unwrap();
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::write(dir.path().join("tracked.txt"), b"changed during session").unwrap();
    std::fs::write(dir.path().join("dirty.txt"), b"after").unwrap();
    std::fs::write(dir.path().join("new.txt"), b"new").unwrap();
    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    assert_eq!(change_value(&changes, "dirty.txt")["kind"], "preExisting");
    assert_eq!(change_value(&changes, "tracked.txt")["kind"], "preExisting");
    assert_eq!(change_value(&changes, "new.txt")["kind"], "addedBySession");
    let result = ResultRecord::new("cmd", 0, 1, "ok", None);
    assert_eq!(result.command_label, "cmd");
    assert_ne!(result.summary, "PASS");
    assert_eq!(
        ResultRecord::new("cmd", 1, 1, "err", Some("..\\secret".into())).artifact_path,
        None
    );
}

#[test]
fn result_record_sanitizes_and_bounds_untrusted_command_label() {
    let label = format!("{}\r\nSECRET\u{1b}[31m", "é".repeat(300));

    let result = ResultRecord::new(label, 0, 1, "ok", None);

    assert_eq!(result.command_label.chars().count(), 256);
    assert!(result
        .command_label
        .chars()
        .all(|character| !character.is_control()));
    assert_eq!(result.command_label, "é".repeat(256));
    assert!(!result.command_label.contains("SECRET"));
}

#[test]
fn allows_safe_not_yet_existing_artifact_and_rejects_backslash_escape() {
    let dir = tempfile::tempdir().unwrap();
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let mut command = std::process::Command::new("cmd");
    command.args(["/C", "exit", "0"]);
    let result = result_from_command_in_root(
        &root,
        "cmd",
        &mut command,
        Some(std::path::Path::new("out\\report.txt")),
    )
    .unwrap();
    assert_eq!(result.artifact_path.as_deref(), Some("out/report.txt"));
    let mut command = std::process::Command::new("cmd");
    command.args(["/C", "exit", "0"]);
    assert!(result_from_command_in_root(
        &root,
        "cmd",
        &mut command,
        Some(std::path::Path::new("..\\escape"))
    )
    .is_err());
}

#[cfg(unix)]
#[test]
fn rejects_symlink_artifact_and_tracked_symlink_escape() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    symlink(outside.path(), dir.path().join("linked")).unwrap();
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let mut command = std::process::Command::new("true");
    assert!(result_from_command_in_root(
        &root,
        "true",
        &mut command,
        Some(std::path::Path::new("linked/out.txt"))
    )
    .is_err());
    std::process::Command::new("git")
        .args(["init"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    symlink(
        outside.path().join("elsewhere"),
        dir.path().join("tracked-link"),
    )
    .unwrap();
    std::process::Command::new("git")
        .args(["add", "tracked-link"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(ChangeCollector::capture_baseline(&root).is_err());
}

#[cfg(unix)]
#[test]
fn rejects_broken_symlink_ancestor_for_artifact_path() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    symlink("missing-target", dir.path().join("broken")).unwrap();
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let mut command = std::process::Command::new("true");
    assert!(result_from_command_in_root(
        &root,
        "true",
        &mut command,
        Some(std::path::Path::new("broken/out.txt")),
    )
    .is_err());
}

#[cfg(unix)]
#[test]
fn rejects_tracked_broken_symlink_during_baseline_capture() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    std::process::Command::new("git")
        .args(["init"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    symlink("missing-target", dir.path().join("broken-link")).unwrap();
    let add = std::process::Command::new("git")
        .args(["add", "broken-link"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(add.status.success());
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    assert!(ChangeCollector::capture_baseline(&root).is_err());
}

#[test]
fn classifies_clean_tracked_deletion_as_deleted_by_session() {
    let dir = tempfile::tempdir().unwrap();
    std::process::Command::new("git")
        .args(["init"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    std::process::Command::new("git")
        .args(["config", "user.email", "test@example.invalid"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    std::process::Command::new("git")
        .args(["config", "user.name", "Test"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    std::fs::write(dir.path().join("tracked.txt"), b"tracked").unwrap();
    std::process::Command::new("git")
        .args(["add", "tracked.txt"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    std::process::Command::new("git")
        .args(["commit", "-m", "baseline"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::remove_file(dir.path().join("tracked.txt")).unwrap();
    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    assert!(changes.iter().any(|c| c.path == "tracked.txt"
        && matches!(
            c.kind,
            game_studio_backend::workspace::ChangeKind::DeletedBySession
        )));
}

#[test]
fn rename_reports_destination_without_original_path() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(dir.path())
            .output()
            .unwrap()
    };
    git(&["init"]);
    git(&["config", "user.email", "test@example.invalid"]);
    git(&["config", "user.name", "Test"]);
    std::fs::write(dir.path().join("before.txt"), b"content").unwrap();
    git(&["add", "before.txt"]);
    git(&["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    git(&["mv", "before.txt", "after.txt"]);

    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    assert!(changes.iter().any(|change| change.path == "after.txt"));
    assert!(!changes.iter().any(|change| change.path == "before.txt"));
}

#[test]
fn change_wire_contract_includes_bounded_unified_text_diff() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("tracked.txt"), "before\n").unwrap();
    git(dir.path(), &["add", "tracked.txt"]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::write(dir.path().join("tracked.txt"), "after é\n").unwrap();

    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    let value = change_value(&changes, "tracked.txt");
    let diff = value.get("diff").expect("diff preview must be present");
    let text = diff["text"].as_str().unwrap();
    assert!(text.contains("--- a/tracked.txt"));
    assert!(text.contains("+++ b/tracked.txt"));
    assert!(text.contains("-before"));
    assert!(text.contains("+after é"));
    assert_eq!(diff["binary"], false);
    assert_eq!(diff["truncated"], false);
    assert!(text.len() <= 64 * 1024);
    assert!(value.get("previousPath").is_none());
}

#[test]
fn text_diff_content_that_mentions_binary_markers_remains_text() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("notes.txt"), "before\n").unwrap();
    git(dir.path(), &["add", "notes.txt"]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::write(
        dir.path().join("notes.txt"),
        "Binary files are still discussed as text.\nGIT binary patch is documentation.\n",
    )
    .unwrap();

    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    let diff = change_value(&changes, "notes.txt")["diff"].clone();
    assert_eq!(diff["binary"], false);
    assert!(diff["text"]
        .as_str()
        .unwrap()
        .contains("+Binary files are still discussed as text."));
    assert!(diff["text"]
        .as_str()
        .unwrap()
        .contains("+GIT binary patch is documentation."));
}

#[test]
fn rename_reports_exact_source_and_does_not_hide_an_unrelated_deletion() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("before.txt"), "rename me\n").unwrap();
    std::fs::write(dir.path().join("deleted.txt"), "delete me\n").unwrap();
    git(dir.path(), &["add", "before.txt", "deleted.txt"]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    git(dir.path(), &["mv", "before.txt", "after.txt"]);
    std::fs::remove_file(dir.path().join("deleted.txt")).unwrap();

    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    assert_eq!(changes.len(), 2);
    let rename = change_value(&changes, "after.txt");
    assert_eq!(rename["previousPath"], "before.txt");
    assert_eq!(rename["kind"], "modifiedBySession");
    assert!(!changes.iter().any(|change| change.path == "before.txt"));
    assert_eq!(
        change_value(&changes, "deleted.txt")["kind"],
        "deletedBySession"
    );
}

#[test]
fn committed_rename_keeps_source_metadata_from_the_captured_head() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("before.txt"), "rename me\n").unwrap();
    git(dir.path(), &["add", "before.txt"]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    git(dir.path(), &["mv", "before.txt", "after.txt"]);
    git(dir.path(), &["commit", "-m", "rename"]);

    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    assert_eq!(changes.len(), 1);
    let rename = change_value(&changes, "after.txt");
    assert_eq!(rename["previousPath"], "before.txt");
    assert_eq!(rename["kind"], "modifiedBySession");
}

#[test]
fn unchanged_preexisting_rename_is_not_reported_as_a_session_change() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("before.txt"), "rename me\n").unwrap();
    git(dir.path(), &["add", "before.txt"]);
    git(dir.path(), &["commit", "-m", "baseline"]);
    git(dir.path(), &["mv", "before.txt", "after.txt"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();

    assert!(ChangeCollector::collect(&root, &baseline)
        .unwrap()
        .is_empty());
}

#[test]
fn diff_pathspec_is_literal_for_git_metacharacters() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("a[1].txt"), "bracket-before\n").unwrap();
    std::fs::write(dir.path().join("a1.txt"), "plain-before\n").unwrap();
    git(dir.path(), &["add", "a[1].txt", "a1.txt"]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::write(dir.path().join("a[1].txt"), "bracket-after\n").unwrap();

    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    let value = change_value(&changes, "a[1].txt");
    let text = value["diff"]["text"].as_str().unwrap();
    assert!(text.contains("+bracket-after"));
    assert!(!text.contains("plain-before"));
}

#[test]
fn oversized_utf8_diff_is_truncated_on_a_character_boundary() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("large.txt"), "before\n").unwrap();
    git(dir.path(), &["add", "large.txt"]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::write(dir.path().join("large.txt"), "é\n".repeat(40_000)).unwrap();

    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    let value = change_value(&changes, "large.txt");
    let text = value["diff"]["text"].as_str().unwrap();
    assert_eq!(value["diff"]["binary"], false);
    assert_eq!(value["diff"]["truncated"], true);
    assert!(text.len() <= 64 * 1024);
    assert!(std::str::from_utf8(text.as_bytes()).is_ok());
}

#[test]
fn binary_diff_returns_metadata_without_file_bytes() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("binary.bin"), [0, 1, 2, 3]).unwrap();
    git(dir.path(), &["add", "binary.bin"]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::write(
        dir.path().join("binary.bin"),
        [0, 255, 83, 85, 80, 69, 82, 83, 69, 67, 82, 69, 84],
    )
    .unwrap();

    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    let value = change_value(&changes, "binary.bin");
    assert_eq!(value["diff"]["binary"], true);
    assert_eq!(value["diff"]["text"], "");
    assert_eq!(value["diff"]["truncated"], false);
    assert!(!value.to_string().contains("SUPERSECRET"));
}

#[test]
fn change_collection_omits_secret_paths_and_bounds_aggregate_diff_text() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    for index in 0..5 {
        std::fs::write(dir.path().join(format!("file-{index}.txt")), "before\n").unwrap();
    }
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::write(dir.path().join(".env"), "TOKEN=do-not-return\n").unwrap();
    std::fs::write(dir.path().join(".ENV"), "TOKEN=do-not-return\n").unwrap();
    std::fs::write(
        dir.path().join("credentials-local.json"),
        "{\"secret\":\"do-not-return\"}\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("private.KEY"), "do-not-return\n").unwrap();
    for index in 0..5 {
        std::fs::write(
            dir.path().join(format!("file-{index}.txt")),
            format!("file-{index}\n").repeat(12_000),
        )
        .unwrap();
    }

    let changes = ChangeCollector::collect(&root, &baseline).unwrap();
    assert!(!changes.iter().any(|change| change.path == ".env"));
    assert!(!changes.iter().any(|change| change.path == ".ENV"));
    assert!(!changes
        .iter()
        .any(|change| change.path == "credentials-local.json"));
    assert!(!changes.iter().any(|change| change.path == "private.KEY"));
    let values: Vec<_> = changes
        .iter()
        .map(|change| serde_json::to_value(change).unwrap())
        .collect();
    let total: usize = values
        .iter()
        .map(|value| value["diff"]["text"].as_str().unwrap().len())
        .sum();
    assert!(total <= 256 * 1024);
    assert!(values
        .iter()
        .any(|value| value["diff"]["truncated"] == true));
}

#[cfg(unix)]
#[test]
fn deleted_change_rejects_a_reparse_ancestor_replacement() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::create_dir(dir.path().join("nested")).unwrap();
    std::fs::write(dir.path().join("nested/tracked.txt"), "before\n").unwrap();
    git(dir.path(), &["add", "nested/tracked.txt"]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::remove_file(dir.path().join("nested/tracked.txt")).unwrap();
    std::fs::remove_dir(dir.path().join("nested")).unwrap();
    symlink(outside.path(), dir.path().join("nested")).unwrap();

    let error = ChangeCollector::collect(&root, &baseline).unwrap_err();
    assert_eq!(error.code, "git_status_failed");
    assert!(!error
        .message
        .contains(outside.path().to_string_lossy().as_ref()));
}

#[cfg(windows)]
#[test]
fn deleted_change_rejects_a_reparse_ancestor_replacement_when_supported() {
    use std::os::windows::fs::symlink_dir;

    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::create_dir(dir.path().join("nested")).unwrap();
    std::fs::write(dir.path().join("nested/tracked.txt"), "before\n").unwrap();
    git(dir.path(), &["add", "nested/tracked.txt"]);
    git(dir.path(), &["commit", "-m", "baseline"]);

    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let baseline = ChangeCollector::capture_baseline(&root).unwrap();
    std::fs::remove_file(dir.path().join("nested/tracked.txt")).unwrap();
    std::fs::remove_dir(dir.path().join("nested")).unwrap();
    match symlink_dir(outside.path(), dir.path().join("nested")) {
        Ok(()) => {
            let error = ChangeCollector::collect(&root, &baseline).unwrap_err();
            assert_eq!(error.code, "git_status_failed");
            assert!(!error
                .message
                .contains(outside.path().to_string_lossy().as_ref()));
        }
        Err(error)
            if error.kind() == std::io::ErrorKind::PermissionDenied
                || error.raw_os_error() == Some(1314) =>
        {
            eprintln!("Windows reparse fixture unavailable: {error}");
        }
        Err(error) => panic!("unexpected Windows reparse fixture failure: {error}"),
    }
}
