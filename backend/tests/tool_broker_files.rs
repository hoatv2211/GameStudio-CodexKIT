use chrono::{Duration, TimeZone, Utc};
use game_studio_backend::policy::WorkspacePolicy;
use game_studio_backend::state::AppError;
use game_studio_backend::storage::Storage;
use game_studio_backend::tool_broker::{
    FileBroker, FileExecutionGate, FilePersistence, FileWriteRequest, RecoveryArtifact, ToolCall,
    ToolPlan, ToolPlanInput, ToolReceipt,
};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

fn request(path: &str, hash: Option<String>, create_only: bool) -> FileWriteRequest {
    FileWriteRequest {
        task_id: "task-1".into(),
        session_id: "session-1".into(),
        call_id: "call-1".into(),
        plan_digest: "d".repeat(64),
        path: path.into(),
        content: "after".into(),
        expected_sha256: hash,
        create_only,
        approval_granted: true,
        approved_at: Utc.with_ymd_and_hms(2026, 9, 9, 10, 0, 0).unwrap(),
        expires_at: Utc.with_ymd_and_hms(2026, 9, 9, 10, 5, 0).unwrap(),
    }
}
fn broker(root: &Path, data: &Path) -> FileBroker<Storage> {
    FileBroker::new(
        WorkspacePolicy::validate_root(root).unwrap(),
        Storage::new(data),
    )
}
fn valid_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, 9, 10, 1, 0).unwrap()
}
fn execute<P: FilePersistence>(
    files: &FileBroker<P>,
    request: FileWriteRequest,
) -> Result<game_studio_backend::tool_broker::FileWriteResult, AppError> {
    let gate = LiveGate {
        now: Cell::new(valid_now()),
        cancelled: Cell::new(false),
        expires: request.expires_at,
    };
    files.write_with_gate(request, &gate)
}

struct LiveGate {
    now: Cell<chrono::DateTime<Utc>>,
    cancelled: Cell<bool>,
    expires: chrono::DateTime<Utc>,
}
impl FileExecutionGate for LiveGate {
    fn check(&self, request: &FileWriteRequest) -> Result<chrono::DateTime<Utc>, AppError> {
        if !request.approval_granted {
            return Err(AppError::new("tool_approval_denied", "denied"));
        }
        if self.cancelled.get() {
            return Err(AppError::new("task_cancelled", "cancelled"));
        }
        if self.now.get() >= self.expires {
            return Err(AppError::new("approval_expired", "expired"));
        }
        Ok(self.now.get())
    }
}
struct FlipDuringRecovery {
    storage: Storage,
    gate: Rc<LiveGate>,
    cancel: bool,
}
impl FilePersistence for FlipDuringRecovery {
    fn persist_recovery(&self, recovery: &RecoveryArtifact) -> Result<(), AppError> {
        self.storage.persist_recovery(recovery)?;
        if self.cancel {
            self.gate.cancelled.set(true)
        } else {
            self.gate.now.set(self.gate.expires)
        }
        Ok(())
    }
    fn prepare_receipts(&self, receipts: &[ToolReceipt]) -> Result<(), AppError> {
        self.storage.prepare_receipts(receipts)
    }
    fn atomic_replace_checked(
        &self,
        root: &Path,
        relative: &Path,
        expected: Option<&str>,
        content: &[u8],
        create_only: bool,
    ) -> Result<(), AppError> {
        self.storage
            .atomic_replace_checked(root, relative, expected, content, create_only)
    }
    fn restore_target(
        &self,
        root: &Path,
        relative: &Path,
        previous: Option<&str>,
        observed: &str,
        created: bool,
    ) -> Result<(), AppError> {
        self.storage
            .restore_target(root, relative, previous, observed, created)
    }
}
struct TerminalReceiptFails(Storage, Cell<usize>);
impl FilePersistence for TerminalReceiptFails {
    fn persist_recovery(&self, recovery: &RecoveryArtifact) -> Result<(), AppError> {
        self.0.persist_recovery(recovery)
    }
    fn prepare_receipts(&self, receipts: &[ToolReceipt]) -> Result<(), AppError> {
        self.1.set(self.1.get() + 1);
        if self.1.get() == 2 {
            Err(AppError::new(
                "injected_receipt_failure",
                "terminal receipt persistence failed",
            ))
        } else {
            self.0.prepare_receipts(receipts)
        }
    }
    fn atomic_replace_checked(
        &self,
        root: &Path,
        relative: &Path,
        expected: Option<&str>,
        content: &[u8],
        create_only: bool,
    ) -> Result<(), AppError> {
        self.0
            .atomic_replace_checked(root, relative, expected, content, create_only)
    }
    fn restore_target(
        &self,
        root: &Path,
        relative: &Path,
        previous: Option<&str>,
        observed: &str,
        created: bool,
    ) -> Result<(), AppError> {
        self.0
            .restore_target(root, relative, previous, observed, created)
    }
}

struct RecoveryFails(Storage);
impl FilePersistence for RecoveryFails {
    fn persist_recovery(&self, _: &RecoveryArtifact) -> Result<(), AppError> {
        Err(AppError::new(
            "injected_recovery_failure",
            "recovery persistence failed",
        ))
    }
    fn prepare_receipts(&self, receipts: &[ToolReceipt]) -> Result<(), AppError> {
        self.0.prepare_receipts(receipts)
    }
    fn atomic_replace_checked(
        &self,
        root: &Path,
        relative: &Path,
        expected: Option<&str>,
        content: &[u8],
        create_only: bool,
    ) -> Result<(), AppError> {
        self.0
            .atomic_replace_checked(root, relative, expected, content, create_only)
    }
}
struct SwapAtIo(Storage, std::path::PathBuf, std::path::PathBuf);
impl FilePersistence for SwapAtIo {
    fn persist_recovery(&self, recovery: &RecoveryArtifact) -> Result<(), AppError> {
        self.0.persist_recovery(recovery)
    }
    fn prepare_receipts(&self, receipts: &[ToolReceipt]) -> Result<(), AppError> {
        self.0.prepare_receipts(receipts)
    }
    fn atomic_replace_checked(
        &self,
        _: &Path,
        _: &Path,
        _: Option<&str>,
        _: &[u8],
        _: bool,
    ) -> Result<(), AppError> {
        std::fs::rename(&self.1, &self.2).unwrap();
        Err(AppError::new(
            "workspace_path_escape",
            "swap rejected at final IO boundary",
        ))
    }
    fn restore_target(
        &self,
        root: &Path,
        relative: &Path,
        previous: Option<&str>,
        observed: &str,
        created: bool,
    ) -> Result<(), AppError> {
        self.0
            .restore_target(root, relative, previous, observed, created)
    }
}
struct AtomicFails(Storage);
impl FilePersistence for AtomicFails {
    fn persist_recovery(&self, recovery: &RecoveryArtifact) -> Result<(), AppError> {
        self.0.persist_recovery(recovery)
    }
    fn prepare_receipts(&self, receipts: &[ToolReceipt]) -> Result<(), AppError> {
        self.0.prepare_receipts(receipts)
    }
    fn atomic_replace_checked(
        &self,
        _: &Path,
        _: &Path,
        _: Option<&str>,
        _: &[u8],
        _: bool,
    ) -> Result<(), AppError> {
        Err(AppError::new(
            "tool_atomic_replace_failed",
            "injected replacement failure",
        ))
    }
    fn restore_target(
        &self,
        root: &Path,
        relative: &Path,
        previous: Option<&str>,
        observed: &str,
        created: bool,
    ) -> Result<(), AppError> {
        self.0
            .restore_target(root, relative, previous, observed, created)
    }
}
struct WrongPostHash(Storage);
impl FilePersistence for WrongPostHash {
    fn persist_recovery(&self, recovery: &RecoveryArtifact) -> Result<(), AppError> {
        self.0.persist_recovery(recovery)
    }
    fn prepare_receipts(&self, receipts: &[ToolReceipt]) -> Result<(), AppError> {
        self.0.prepare_receipts(receipts)
    }
    fn atomic_replace_checked(
        &self,
        root: &Path,
        relative: &Path,
        expected: Option<&str>,
        _: &[u8],
        create_only: bool,
    ) -> Result<(), AppError> {
        self.0
            .atomic_replace_checked(root, relative, expected, b"wrong", create_only)
    }
    fn restore_target(
        &self,
        root: &Path,
        relative: &Path,
        previous: Option<&str>,
        observed: &str,
        created: bool,
    ) -> Result<(), AppError> {
        self.0
            .restore_target(root, relative, previous, observed, created)
    }
}

struct SwapDuringRestore {
    storage: Storage,
    target: std::path::PathBuf,
    observed_post_sha256: String,
}
impl FilePersistence for SwapDuringRestore {
    fn persist_recovery(&self, recovery: &RecoveryArtifact) -> Result<(), AppError> {
        self.storage.persist_recovery(recovery)
    }
    fn prepare_receipts(&self, receipts: &[ToolReceipt]) -> Result<(), AppError> {
        self.storage.prepare_receipts(receipts)
    }
    fn atomic_replace_checked(
        &self,
        root: &Path,
        relative: &Path,
        expected: Option<&str>,
        content: &[u8],
        create_only: bool,
    ) -> Result<(), AppError> {
        assert_eq!(expected, Some(self.observed_post_sha256.as_str()));
        std::fs::write(&self.target, "newer").unwrap();
        self.storage
            .atomic_replace_checked(root, relative, expected, content, create_only)
    }
}

fn journal_codes(data: &Path) -> Vec<String> {
    let journal = data.join("sessions/session-1/tool-receipts.jsonl");
    if !journal.exists() {
        return Vec::new();
    }
    std::fs::read_to_string(journal)
        .unwrap()
        .lines()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["resultCode"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

fn journal_values(data: &Path) -> Vec<serde_json::Value> {
    let journal = data.join("sessions/session-1/tool-receipts.jsonl");
    if !journal.exists() {
        return Vec::new();
    }
    std::fs::read_to_string(journal)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn listing_is_safe_bounded_and_deterministically_sorted() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for path in ["z/last.txt", "a/first.txt", ".git/config"] {
        let file = project.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "x").unwrap();
    }
    let entries = broker(project.path(), data.path()).list("", 2).unwrap();
    let paths: Vec<_> = entries.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(paths, ["a", "a/first.txt", "z", "z/last.txt"]);
    assert!(paths
        .iter()
        .all(|path| !path.starts_with(".git") && !Path::new(path).is_absolute()));
}

#[test]
fn prefixed_listing_only_traverses_and_bounds_the_requested_subtree() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("src/nested")).unwrap();
    std::fs::write(project.path().join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(project.path().join("src/nested/hidden.rs"), "hidden\n").unwrap();

    let mut unrelated = project.path().join("unrelated");
    for index in 0..=game_studio_backend::workspace::MAX_DEPTH {
        unrelated = unrelated.join(format!("deep-{index}"));
        std::fs::create_dir_all(&unrelated).unwrap();
    }
    for index in 0..=game_studio_backend::workspace::MAX_ENTRIES {
        std::fs::write(
            project.path().join(format!("unrelated/file-{index}.txt")),
            "x",
        )
        .unwrap();
    }

    let entries = broker(project.path(), data.path()).list("src", 1).unwrap();
    let paths: Vec<_> = entries.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(paths, ["src", "src/main.rs", "src/nested"]);

    let root_project = tempfile::tempdir().unwrap();
    std::fs::write(root_project.path().join("top.txt"), "top\n").unwrap();
    let mut deep = root_project.path().join("branch");
    for index in 0..=game_studio_backend::workspace::MAX_DEPTH {
        deep = deep.join(format!("deep-{index}"));
        std::fs::create_dir_all(&deep).unwrap();
    }
    let entries = broker(root_project.path(), data.path())
        .list("", 1)
        .unwrap();
    let paths: Vec<_> = entries.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(paths, ["branch", "top.txt"]);
}

#[test]
fn text_io_denies_binary_secret_and_windows_device_components() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let files = broker(project.path(), data.path());
    std::fs::write(project.path().join("notes.txt"), "hello").unwrap();
    std::fs::write(project.path().join("binary.bin"), [0, 1]).unwrap();
    std::fs::write(project.path().join(".env"), "SECRET=value").unwrap();
    assert_eq!(files.read("notes.txt", true).unwrap().text, "hello");
    assert_eq!(
        files.read("notes.txt", false).unwrap_err().code,
        "tool_approval_required"
    );
    assert_eq!(
        files.read("binary.bin", true).unwrap_err().code,
        "tool_file_not_text"
    );
    assert_eq!(
        files.read(".env", true).unwrap_err().code,
        "workspace_path_denied"
    );
    for path in ["CON", "nul.txt", "AUX.", "COM1.rs", "LPT9 "] {
        assert_eq!(
            files.preview_write(path, "x").unwrap_err().code,
            "workspace_path_escape"
        );
    }
}

#[test]
fn live_cancellation_and_expiry_transitions_prevent_mutation() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "before").unwrap();
    let hash = FileBroker::<Storage>::sha256_file(&target).unwrap();
    let start = Utc.with_ymd_and_hms(2026, 9, 9, 10, 1, 0).unwrap();
    for (cancel, code) in [(true, "task_cancelled"), (false, "approval_expired")] {
        let gate = Rc::new(LiveGate {
            now: Cell::new(start),
            cancelled: Cell::new(false),
            expires: start + Duration::seconds(1),
        });
        let files = FileBroker::new(
            WorkspacePolicy::validate_root(project.path()).unwrap(),
            FlipDuringRecovery {
                storage: Storage::new(data.path()),
                gate: gate.clone(),
                cancel,
            },
        );
        assert_eq!(
            files
                .write_with_gate(request("notes.txt", Some(hash.clone()), false), &*gate)
                .unwrap_err()
                .code,
            code
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "before");
        assert!(journal_codes(data.path()).contains(&code.to_owned()));
    }
}

#[test]
fn approved_write_preflight_failures_are_receipted_before_mutation() {
    let cases = [
        (true, false, "task_cancelled"),
        (false, true, "approval_expired"),
    ];
    for (cancelled, expired, code) in cases {
        let project = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let target = project.path().join("notes.txt");
        std::fs::write(&target, "before").unwrap();
        let hash = FileBroker::<Storage>::sha256_file(&target).unwrap();
        let start = Utc.with_ymd_and_hms(2026, 9, 9, 10, 1, 0).unwrap();
        let gate = LiveGate {
            now: Cell::new(if expired {
                start + Duration::seconds(1)
            } else {
                start
            }),
            cancelled: Cell::new(cancelled),
            expires: start + Duration::seconds(1),
        };
        let files = broker(project.path(), data.path());

        assert_eq!(
            files
                .write_with_gate(request("notes.txt", Some(hash), false), &gate)
                .unwrap_err()
                .code,
            code
        );
        assert_eq!(std::fs::read_to_string(target).unwrap(), "before");
        let receipts = journal_values(data.path());
        assert_eq!(receipts.len(), 1);
        assert_eq!(receipts[0]["path"], "notes.txt");
        assert_eq!(receipts[0]["resultCode"], code);
    }

    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "before").unwrap();
    let files = broker(project.path(), data.path());
    assert_eq!(
        execute(&files, request("notes.txt", Some("0".repeat(64)), false))
            .unwrap_err()
            .code,
        "tool_hash_drift"
    );
    assert_eq!(std::fs::read_to_string(target).unwrap(), "before");
    assert_eq!(journal_codes(data.path()), ["tool_hash_drift"]);
}

#[test]
fn complete_receipt_reservation_failure_preserves_target() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "before").unwrap();
    let hash = FileBroker::<Storage>::sha256_file(&target).unwrap();
    let files = FileBroker::new(
        WorkspacePolicy::validate_root(project.path()).unwrap(),
        TerminalReceiptFails(Storage::new(data.path()), Cell::new(0)),
    );
    assert_eq!(
        execute(&files, request("notes.txt", Some(hash), false))
            .unwrap_err()
            .code,
        "injected_receipt_failure"
    );
    assert_eq!(std::fs::read_to_string(target).unwrap(), "before");
    assert_eq!(
        journal_codes(data.path()),
        ["prepared", "rolled_back_persistence_failure"]
    );

    let created = project.path().join("created.txt");
    let create_files = FileBroker::new(
        WorkspacePolicy::validate_root(project.path()).unwrap(),
        TerminalReceiptFails(Storage::new(data.path()), Cell::new(0)),
    );
    assert_eq!(
        execute(&create_files, request("created.txt", None, true))
            .unwrap_err()
            .code,
        "injected_receipt_failure"
    );
    assert!(
        !created.exists(),
        "unchanged create-only postimage is removed"
    );
}

#[test]
fn recovery_persistence_failure_is_receipted_and_preserves_target() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "before").unwrap();
    let hash = FileBroker::<Storage>::sha256_file(&target).unwrap();
    let files = FileBroker::new(
        WorkspacePolicy::validate_root(project.path()).unwrap(),
        RecoveryFails(Storage::new(data.path())),
    );

    assert_eq!(
        execute(&files, request("notes.txt", Some(hash), false))
            .unwrap_err()
            .code,
        "injected_recovery_failure"
    );
    assert_eq!(std::fs::read_to_string(target).unwrap(), "before");
    assert_eq!(journal_codes(data.path()), ["injected_recovery_failure"]);
}

#[test]
fn approval_denial_and_atomic_failure_preserve_target_and_write_true_terminal_receipts() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "before").unwrap();
    let hash = FileBroker::<Storage>::sha256_file(&target).unwrap();
    let files = broker(project.path(), data.path());
    let mut denied = request("notes.txt", Some(hash.clone()), false);
    denied.approval_granted = false;
    assert_eq!(
        execute(&files, denied).unwrap_err().code,
        "tool_approval_denied"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"before");
    assert!(journal_codes(data.path()).is_empty());
    let failing = FileBroker::new(
        WorkspacePolicy::validate_root(project.path()).unwrap(),
        AtomicFails(Storage::new(data.path())),
    );
    assert_eq!(
        execute(&failing, request("notes.txt", Some(hash), false))
            .unwrap_err()
            .code,
        "tool_atomic_replace_failed"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"before");
    assert_eq!(
        journal_codes(data.path()),
        ["prepared", "tool_atomic_replace_failed"]
    );
}

#[test]
fn post_hash_failure_rolls_back_and_records_failure_not_success() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "before").unwrap();
    let hash = FileBroker::<Storage>::sha256_file(&target).unwrap();
    let files = FileBroker::new(
        WorkspacePolicy::validate_root(project.path()).unwrap(),
        WrongPostHash(Storage::new(data.path())),
    );
    assert_eq!(
        execute(&files, request("notes.txt", Some(hash), false))
            .unwrap_err()
            .code,
        "tool_post_write_hash_mismatch"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"before");
    assert_eq!(
        journal_codes(data.path()),
        ["prepared", "rolled_back_persistence_failure"]
    );
}

#[test]
fn denials_and_swap_seam_preserve_the_actual_targets() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    let denied_file = project.path().join(".env");
    std::fs::write(&target, "before").unwrap();
    std::fs::write(&denied_file, "SECRET=value").unwrap();
    let hash = FileBroker::<Storage>::sha256_file(&target).unwrap();
    let files = broker(project.path(), data.path());
    for (req, code) in [
        (
            request("notes.txt", Some("0".repeat(64)), false),
            "tool_hash_drift",
        ),
        (
            request(".env", Some("0".repeat(64)), false),
            "workspace_path_denied",
        ),
        (
            request("../escape.txt", None, true),
            "workspace_path_escape",
        ),
        (
            request("missing/new.txt", None, true),
            "workspace_parent_missing",
        ),
    ] {
        assert_eq!(execute(&files, req).unwrap_err().code, code);
    }
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "before");
    assert_eq!(
        std::fs::read_to_string(&denied_file).unwrap(),
        "SECRET=value"
    );
    assert!(!project.path().parent().unwrap().join("escape.txt").exists());
    let parked = project.path().join("parked.txt");
    let swap = FileBroker::new(
        WorkspacePolicy::validate_root(project.path()).unwrap(),
        SwapAtIo(Storage::new(data.path()), target.clone(), parked.clone()),
    );
    assert_eq!(
        execute(&swap, request("notes.txt", Some(hash), false))
            .unwrap_err()
            .code,
        "workspace_path_escape"
    );
    assert_eq!(std::fs::read_to_string(parked).unwrap(), "before");
    assert!(!target.exists());
    assert_eq!(
        journal_codes(data.path()).last().unwrap(),
        "workspace_path_escape"
    );
}

#[cfg(unix)]
#[test]
fn unix_file_and_directory_symlink_writes_never_follow_the_link() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let outside_file = outside.path().join("outside.txt");
    std::fs::write(&outside_file, "outside").unwrap();
    std::os::unix::fs::symlink(&outside_file, project.path().join("linked.txt")).unwrap();
    std::os::unix::fs::symlink(outside.path(), project.path().join("linked-dir")).unwrap();
    let files = broker(project.path(), data.path());
    assert!(execute(&files, request("linked.txt", Some("0".repeat(64)), false)).is_err());
    assert!(execute(&files, request("linked-dir/new.txt", None, true)).is_err());
    assert_eq!(std::fs::read_to_string(outside_file).unwrap(), "outside");
    assert!(!outside.path().join("new.txt").exists());
}

#[test]
fn successful_write_persists_recovery_and_sanitized_receipts() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "before").unwrap();
    let hash = FileBroker::<Storage>::sha256_file(&target).unwrap();
    let files = broker(project.path(), data.path());
    let result = execute(&files, request("notes.txt", Some(hash), false)).unwrap();
    assert_eq!(
        result.post_sha256,
        FileBroker::<Storage>::sha256_file(&target).unwrap()
    );
    assert_eq!(std::fs::read_to_string(target).unwrap(), "after");
    let receipts =
        std::fs::read_to_string(data.path().join("sessions/session-1/tool-receipts.jsonl"))
            .unwrap();
    assert!(!receipts.contains("before"));
    assert_eq!(journal_codes(data.path()), ["prepared", "success"]);
}

#[test]
fn task_one_plan_shape_remains_compatible() {
    let plan = ToolPlan::try_from(ToolPlanInput {
        task_id: "task-1".into(),
        session_id: "session-1".into(),
        project_id: "project-1".into(),
        runtime: "openai-compatible".into(),
        call_id: "call-1".into(),
        call: ToolCall::parse(
            "write_project_text",
            r#"{"path":"notes.txt","content":"x","createOnly":true}"#,
        )
        .unwrap(),
    })
    .unwrap();
    assert_eq!(plan.target_paths, ["notes.txt"]);
    let write = FileWriteRequest::from_approved_plan(
        &plan,
        Utc.with_ymd_and_hms(2026, 9, 9, 10, 0, 0).unwrap(),
        Utc.with_ymd_and_hms(2026, 9, 9, 10, 5, 0).unwrap(),
    )
    .unwrap();
    assert!(write.create_only);
    assert_eq!(write.path, "notes.txt");
}

#[test]
fn invalid_execution_metadata_is_rejected_before_recovery_persistence() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "before").unwrap();
    let hash = FileBroker::<Storage>::sha256_file(&target).unwrap();
    let files = broker(project.path(), data.path());
    let mut invalid = request("notes.txt", Some(hash), false);
    invalid.session_id = "session/escape".into();
    assert_eq!(
        execute(&files, invalid).unwrap_err().code,
        "tool_context_invalid"
    );
    assert_eq!(std::fs::read_to_string(target).unwrap(), "before");
    assert!(!data.path().join("sessions").exists());
}

#[test]
fn recovery_binds_restore_and_create_removal_to_observed_postimage() {
    let project = tempfile::tempdir().unwrap();
    let storage = Storage::new(tempfile::tempdir().unwrap().path());
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "after").unwrap();
    let observed = FileBroker::<Storage>::sha256_file(&target).unwrap();
    storage
        .restore_target(
            project.path(),
            Path::new("notes.txt"),
            Some("before"),
            &observed,
            false,
        )
        .unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "before");

    std::fs::write(&target, "after").unwrap();
    let observed = FileBroker::<Storage>::sha256_file(&target).unwrap();
    std::fs::write(&target, "newer").unwrap();
    assert_eq!(
        storage
            .restore_target(
                project.path(),
                Path::new("notes.txt"),
                Some("before"),
                &observed,
                false
            )
            .unwrap_err()
            .code,
        "tool_recovery_required"
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "newer");

    let created = project.path().join("created.txt");
    std::fs::write(&created, "after").unwrap();
    let observed = FileBroker::<Storage>::sha256_file(&created).unwrap();
    storage
        .restore_target(
            project.path(),
            Path::new("created.txt"),
            None,
            &observed,
            true,
        )
        .unwrap();
    assert!(!created.exists());

    std::fs::write(&created, "after").unwrap();
    let observed = FileBroker::<Storage>::sha256_file(&created).unwrap();
    std::fs::write(&created, "newer").unwrap();
    assert_eq!(
        storage
            .restore_target(
                project.path(),
                Path::new("created.txt"),
                None,
                &observed,
                true
            )
            .unwrap_err()
            .code,
        "tool_recovery_required"
    );
    assert_eq!(std::fs::read_to_string(created).unwrap(), "newer");
}

#[test]
fn recovery_revalidates_replacement_at_the_final_atomic_boundary() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let target = project.path().join("notes.txt");
    std::fs::write(&target, "after").unwrap();
    let observed_post_sha256 = FileBroker::<Storage>::sha256_file(&target).unwrap();
    let storage = SwapDuringRestore {
        storage: Storage::new(data.path()),
        target: target.clone(),
        observed_post_sha256: observed_post_sha256.clone(),
    };

    assert_eq!(
        storage
            .restore_target(
                project.path(),
                Path::new("notes.txt"),
                Some("before"),
                &observed_post_sha256,
                false,
            )
            .unwrap_err()
            .code,
        "tool_recovery_required"
    );
    assert_eq!(std::fs::read_to_string(target).unwrap(), "newer");
}

#[cfg(windows)]
#[test]
fn windows_symlink_write_is_rejected_when_privileged_fixture_is_available() {
    let project = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let outside_file = outside.path().join("outside.txt");
    std::fs::write(&outside_file, "outside").unwrap();
    let link = project.path().join("linked.txt");
    if std::os::windows::fs::symlink_file(&outside_file, &link).is_err() {
        return;
    }
    let files = broker(project.path(), data.path());
    assert!(execute(&files, request("linked.txt", Some("0".repeat(64)), false)).is_err());
    assert_eq!(std::fs::read_to_string(outside_file).unwrap(), "outside");
}
