use game_studio_backend::policy::WorkspacePolicy;
use game_studio_backend::workspace::{ListFilesRequest, WorkspaceFiles};

#[test]
fn rejects_relative_foreign_and_network_roots() {
    for path in [
        std::path::Path::new("relative"),
        std::path::Path::new("C:/other"),
        std::path::Path::new(r"\\server\share"),
    ] {
        assert!(WorkspacePolicy::validate_root(path).is_err());
    }
}

#[test]
fn lists_bounded_non_ignored_files_and_reads_binary_as_classified() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("node_modules")).unwrap();
    std::fs::write(dir.path().join(".git/ignored"), b"x").unwrap();
    std::fs::write(dir.path().join("main.txt"), b"hello").unwrap();
    std::fs::write(dir.path().join("data.bin"), [0, 1, 2, 255]).unwrap();
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let files = WorkspaceFiles::list(&root, ListFilesRequest::default()).unwrap();
    assert!(files.iter().all(|entry| !entry.path.starts_with(".git/")));
    let preview = WorkspaceFiles::read_text(&root, std::path::Path::new("data.bin")).unwrap();
    assert!(preview.binary);
}

#[test]
fn direct_preview_rejects_secret_and_ignored_paths() {
    let dir = tempfile::tempdir().unwrap();
    for relative in [
        ".env",
        ".ENV.local",
        "credentials-local.json",
        "private.KEY",
        "node_modules/package.txt",
    ] {
        let path = dir.path().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"not-for-renderer").unwrap();
    }
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();

    for relative in [
        ".env",
        ".ENV.local",
        "credentials-local.json",
        "private.KEY",
        "node_modules/package.txt",
    ] {
        let error = WorkspaceFiles::read_text(&root, std::path::Path::new(relative)).unwrap_err();
        assert_eq!(error.code, "workspace_path_denied", "path: {relative}");
        assert!(!error.message.contains(relative), "path leaked: {relative}");
    }
}

#[test]
fn traversal_depth_entry_and_metadata_bounds_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let mut current = dir.path().to_path_buf();
    for i in 0..10 {
        current = current.join(format!("d{i}"));
        std::fs::create_dir_all(&current).unwrap();
    }
    std::fs::write(current.join("deep.txt"), b"x").unwrap();
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    assert!(WorkspaceFiles::list(&root, ListFilesRequest::default()).is_err());
}

#[test]
fn split_utf8_at_preview_cap_is_text_and_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![b'a'; game_studio_backend::workspace::MAX_TEXT_BYTES - 1];
    bytes.extend_from_slice("é".as_bytes());
    std::fs::write(dir.path().join("utf8.txt"), bytes).unwrap();
    let root = WorkspacePolicy::validate_root(dir.path()).unwrap();
    let preview = WorkspaceFiles::read_text(&root, std::path::Path::new("utf8.txt")).unwrap();
    assert!(!preview.binary);
    assert!(preview.truncated);
}
