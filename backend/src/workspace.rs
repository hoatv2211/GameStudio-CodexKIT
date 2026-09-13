use crate::policy::{
    is_denied_project_path, is_reparse, resolve_inside, CanonicalProjectRoot, WorkspacePolicy,
};
use crate::state::AppError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

pub const MAX_DEPTH: usize = 8;
pub const MAX_ENTRIES: usize = 500;
pub const MAX_METADATA_BYTES: usize = 256 * 1024;
pub const MAX_TEXT_BYTES: usize = 256 * 1024;
pub const MAX_ARTIFACT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_DIFF_BYTES_PER_FILE: usize = 64 * 1024;
pub const MAX_DIFF_BYTES_TOTAL: usize = 256 * 1024;
const MAX_GIT_METADATA_BYTES: usize = 256 * 1024;
const MAX_GIT_ERROR_BYTES: usize = 4096;

#[derive(Debug, Clone, Default)]
pub struct ListFilesRequest {
    pub include_ignored: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub directory: bool,
    pub binary: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TextPreview {
    pub text: String,
    pub binary: bool,
    pub truncated: bool,
}

pub struct WorkspaceFiles;
impl WorkspaceFiles {
    pub fn list(
        root: &CanonicalProjectRoot,
        request: ListFilesRequest,
    ) -> Result<Vec<FileEntry>, AppError> {
        WorkspacePolicy::revalidate_root(root)?;
        let mut out = Vec::new();
        let mut bytes = 0usize;
        visit(
            root.as_path(),
            root.as_path(),
            0,
            None,
            &request,
            &mut out,
            &mut bytes,
        )?;
        Ok(out)
    }

    pub(crate) fn list_subtree(
        root: &CanonicalProjectRoot,
        relative: &Path,
        max_depth: usize,
    ) -> Result<Vec<FileEntry>, AppError> {
        WorkspacePolicy::revalidate_root(root)?;
        if is_denied_project_path(relative) {
            return Err(AppError::new(
                "workspace_path_denied",
                "Workspace path is not available for this operation.",
            ));
        }
        let (start, rel) = resolve_inside(root, relative)?;
        let metadata = std::fs::symlink_metadata(&start).map_err(|_| {
            AppError::new(
                "workspace_list_failed",
                "Workspace metadata could not be read.",
            )
        })?;
        if !metadata.is_dir() {
            return Err(AppError::new(
                "workspace_path_invalid",
                "Workspace list prefix must name a directory.",
            ));
        }
        let mut out = vec![FileEntry {
            path: rel.clone(),
            size: metadata.len(),
            directory: true,
            binary: false,
        }];
        let mut bytes = rel.len().saturating_add(32);
        visit(
            root.as_path(),
            &start,
            0,
            Some(max_depth),
            &ListFilesRequest::default(),
            &mut out,
            &mut bytes,
        )?;
        Ok(out)
    }
    pub fn read_text(
        root: &CanonicalProjectRoot,
        relative: &Path,
    ) -> Result<TextPreview, AppError> {
        WorkspacePolicy::revalidate_root(root)?;
        if is_ignored_preview_path(relative) {
            return Err(AppError::new(
                "workspace_path_denied",
                "Workspace path is not available for preview.",
            ));
        }
        let (path, _) = resolve_inside(root, relative)?;
        let file = std::fs::File::open(&path).map_err(|_| {
            AppError::new("workspace_read_failed", "Workspace file could not be read.")
        })?;
        let mut data = Vec::new();
        std::io::Read::take(file, (MAX_TEXT_BYTES + 4) as u64)
            .read_to_end(&mut data)
            .map_err(|_| {
                AppError::new("workspace_read_failed", "Workspace file could not be read.")
            })?;
        let binary = if data.contains(&0) {
            true
        } else if std::str::from_utf8(&data).is_ok() {
            false
        } else if data.len() > MAX_TEXT_BYTES {
            std::str::from_utf8(&data)
                .err()
                .map(|e| e.valid_up_to() < MAX_TEXT_BYTES.saturating_sub(4))
                .unwrap_or(false)
        } else {
            true
        };
        if binary {
            return Ok(TextPreview {
                text: String::new(),
                binary: true,
                truncated: false,
            });
        }
        let truncated = data.len() > MAX_TEXT_BYTES;
        let bytes = &data[..data.len().min(MAX_TEXT_BYTES)];
        let text = match std::str::from_utf8(bytes) {
            Ok(value) => value.to_owned(),
            Err(error) => String::from_utf8_lossy(&bytes[..error.valid_up_to()]).into_owned(),
        };
        Ok(TextPreview {
            text,
            binary: false,
            truncated,
        })
    }

    pub fn artifact_sha256(
        root: &CanonicalProjectRoot,
        relative: &Path,
    ) -> Result<String, AppError> {
        WorkspacePolicy::revalidate_root(root)?;
        if is_ignored_preview_path(relative) {
            return Err(AppError::new(
                "workspace_path_denied",
                "Artifact path is not available for preview.",
            ));
        }
        let (path, _) = resolve_inside(root, relative)?;
        let metadata = std::fs::symlink_metadata(&path)
            .map_err(|_| AppError::new("artifact_missing", "Recorded artifact is unavailable."))?;
        if !metadata.is_file() || metadata.len() > MAX_ARTIFACT_BYTES as u64 {
            return Err(AppError::new(
                "artifact_unsupported",
                "Recorded artifact is not a bounded regular file.",
            ));
        }
        let bytes = std::fs::read(path)
            .map_err(|_| AppError::new("artifact_read_failed", "Artifact could not be read."))?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }
}
fn visit(
    root: &Path,
    dir: &Path,
    depth: usize,
    max_depth: Option<usize>,
    req: &ListFilesRequest,
    out: &mut Vec<FileEntry>,
    total: &mut usize,
) -> Result<(), AppError> {
    if depth > MAX_DEPTH {
        return Err(AppError::new(
            "workspace_depth_limit",
            "Workspace file depth exceeds the limit.",
        ));
    }
    let entries = std::fs::read_dir(dir).map_err(|_| {
        AppError::new(
            "workspace_list_failed",
            "Workspace directory could not be read.",
        )
    })?;
    for item in entries {
        let item = item.map_err(|_| {
            AppError::new(
                "workspace_list_failed",
                "Workspace directory could not be read.",
            )
        })?;
        let name = item.file_name();
        let name = name.to_str().ok_or_else(|| {
            AppError::new(
                "workspace_path_invalid",
                "Workspace path is not valid UTF-8.",
            )
        })?;
        if name.chars().any(char::is_control) {
            return Err(AppError::new(
                "workspace_path_invalid",
                "Workspace path contains unsupported control characters.",
            ));
        }
        if !req.include_ignored && is_ignored_name(name) {
            continue;
        }
        let path = item.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|_| {
            AppError::new(
                "workspace_list_failed",
                "Workspace metadata could not be read.",
            )
        })?;
        if is_reparse(&meta) {
            return Err(AppError::new(
                "workspace_reparse_point",
                "Reparse-point workspace entries are not supported.",
            ));
        }
        let canonical = std::fs::canonicalize(&path).map_err(|_| {
            AppError::new(
                "workspace_path_escape",
                "Workspace path could not be resolved.",
            )
        })?;
        if !canonical.starts_with(root)
            || crate::policy::has_reparse_ancestor_between_public(root, &path)?
        {
            return Err(AppError::new(
                "workspace_path_escape",
                "Workspace path is outside the project root.",
            ));
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if rel.chars().any(char::is_control) {
            return Err(AppError::new(
                "workspace_path_invalid",
                "Workspace path contains unsupported control characters.",
            ));
        }
        *total = total.saturating_add(rel.len() + 32);
        if *total > MAX_METADATA_BYTES {
            return Err(AppError::new(
                "workspace_metadata_limit",
                "Workspace metadata exceeds the limit.",
            ));
        }
        if out.len() >= MAX_ENTRIES {
            return Err(AppError::new(
                "workspace_entry_limit",
                "Workspace entry count exceeds the limit.",
            ));
        }
        let directory = meta.is_dir();
        let binary = !directory
            && std::fs::File::open(&path)
                .ok()
                .map(|mut f| {
                    use std::io::Read;
                    let mut b = [0u8; 8192];
                    let n = f.read(&mut b).unwrap_or(0);
                    b[..n].contains(&0) || std::str::from_utf8(&b[..n]).is_err()
                })
                .unwrap_or(true);
        out.push(FileEntry {
            path: rel,
            size: meta.len(),
            directory,
            binary,
        });
        if directory && max_depth.is_none_or(|limit| depth.saturating_add(1) < limit) {
            visit(root, &path, depth + 1, max_depth, req, out, total)?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    PreExisting,
    AddedBySession,
    ModifiedBySession,
    DeletedBySession,
    Unknown,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffPreview {
    pub text: String,
    pub binary: bool,
    pub truncated: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRecord {
    pub path: String,
    pub kind: ChangeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<DiffPreview>,
}
#[derive(Debug, Clone)]
pub struct Baseline {
    entries: HashMap<String, BaselineEntry>,
    head_oid: Option<String>,
}
#[derive(Debug, Clone)]
struct BaselineEntry {
    status: String,
    hash: Option<u64>,
    binary: bool,
    previous_path: Option<String>,
}

pub struct ChangeCollector;
impl ChangeCollector {
    pub fn capture_baseline(root: &CanonicalProjectRoot) -> Result<Baseline, AppError> {
        WorkspacePolicy::revalidate_root(root)?;
        Ok(Baseline {
            entries: git_entries(root.as_path())?,
            head_oid: git_head_oid(root.as_path())?,
        })
    }
    pub fn collect(
        root: &CanonicalProjectRoot,
        baseline: &Baseline,
    ) -> Result<Vec<ChangeRecord>, AppError> {
        WorkspacePolicy::revalidate_root(root)?;
        let mut current = git_entries(root.as_path())?;
        if let Some(head_oid) = baseline.head_oid.as_deref() {
            for (destination, source) in git_renames(root.as_path(), head_oid)? {
                if let Some(entry) = current.get_mut(&destination) {
                    entry.previous_path.get_or_insert(source);
                }
            }
        }
        let mut paths: BTreeSet<String> = baseline.entries.keys().cloned().collect();
        paths.extend(current.keys().cloned());
        let renamed_sources: HashSet<&str> = current
            .values()
            .filter_map(|entry| entry.previous_path.as_deref())
            .collect();
        let mut result = Vec::new();
        let mut diff_budget = MAX_DIFF_BYTES_TOTAL;
        for path in paths {
            if renamed_sources.contains(path.as_str()) && !current.contains_key(&path) {
                continue;
            }
            let b = baseline.entries.get(&path);
            let c = current.get(&path);
            let previous_path = c.and_then(|entry| entry.previous_path.clone());
            let rename_baseline = previous_path
                .as_ref()
                .and_then(|source| baseline.entries.get(source));
            let kind = match (b, c, rename_baseline) {
                (_, Some(_), Some(old)) if !old.status.trim().is_empty() => ChangeKind::PreExisting,
                (_, Some(_), Some(_)) => ChangeKind::ModifiedBySession,
                (None, Some(_), None) => ChangeKind::AddedBySession,
                (Some(old), None, None) if old.status.trim().is_empty() => {
                    ChangeKind::DeletedBySession
                }
                (Some(old), _, None) if !old.status.trim().is_empty() => ChangeKind::PreExisting,
                (Some(old), Some(now), None) if now.hash.is_none() && old.hash.is_some() => {
                    ChangeKind::DeletedBySession
                }
                (Some(old), Some(now), None)
                    if old.hash != now.hash || old.status != now.status =>
                {
                    ChangeKind::ModifiedBySession
                }
                _ => ChangeKind::Unknown,
            };
            let changed = match (b, c) {
                (Some(left), Some(right)) => {
                    left.status != right.status
                        || left.hash != right.hash
                        || left.previous_path != right.previous_path
                }
                (None, Some(_)) | (Some(_), None) => true,
                (None, None) => false,
            };
            if changed {
                let diff = collect_diff(
                    root.as_path(),
                    baseline,
                    &path,
                    previous_path.as_deref(),
                    c,
                    diff_budget.min(MAX_DIFF_BYTES_PER_FILE),
                )?;
                diff_budget = diff_budget.saturating_sub(diff.text.len());
                result.push(ChangeRecord {
                    path,
                    kind,
                    previous_path,
                    diff: Some(diff),
                });
            }
        }
        Ok(result)
    }
}
fn git_entries(root: &Path) -> Result<HashMap<String, BaselineEntry>, AppError> {
    let status_output = run_bounded_git_command(
        Command::new("git")
            .args(["status", "--porcelain=v1", "-z", "--untracked-files=all"])
            .current_dir(root),
        MAX_GIT_METADATA_BYTES,
        "git_status_failed",
        "Git status could not be collected.",
    )?;
    if status_output.stdout_truncated {
        return Err(AppError::new(
            "git_status_bounds",
            "Git status output exceeded the safety limit.",
        ));
    }
    if !status_output.status.success() {
        return Err(AppError::new(
            "git_status_failed",
            "Git status could not be collected.",
        ));
    }
    let mut map = HashMap::new();
    let records: Vec<&[u8]> = status_output
        .stdout
        .split(|b| *b == 0)
        .filter(|x| !x.is_empty())
        .collect();
    let mut index = 0;
    while index < records.len() {
        let record = records[index];
        if record.len() < 4 {
            return Err(AppError::new(
                "git_status_failed",
                "Git status returned malformed metadata.",
            ));
        }
        let status = String::from_utf8_lossy(&record[..2]).into_owned();
        let path = std::str::from_utf8(&record[3..])
            .map_err(|_| {
                AppError::new(
                    "git_status_failed",
                    "Git status contains an unsupported path.",
                )
            })?
            .replace('\\', "/");
        let renamed = status.as_bytes().contains(&b'R');
        let copied = status.as_bytes().contains(&b'C');
        let previous_path = if renamed || copied {
            // Porcelain -z emits the destination first, then the original path.
            index += 1;
            if index >= records.len() {
                return Err(AppError::new(
                    "git_status_failed",
                    "Git status returned malformed rename metadata.",
                ));
            }
            let source = parse_git_path(records[index])?;
            validate_git_path(root, &source)?;
            Some(source)
        } else {
            None
        };
        validate_git_path(root, &path)?;
        if is_ignored_path(&path) || previous_path.as_deref().is_some_and(is_ignored_path) {
            index += 1;
            continue;
        }
        validate_relative_path(&path)?;
        let full = safe_git_path(root, &path)?;
        map.insert(
            path,
            BaselineEntry {
                status,
                hash: hash_file(&full),
                binary: is_binary_file(&full),
                previous_path: renamed.then_some(previous_path).flatten(),
            },
        );
        index += 1;
    }
    let tracked_output = run_bounded_git_command(
        Command::new("git")
            .args(["ls-files", "-z"])
            .current_dir(root),
        MAX_GIT_METADATA_BYTES,
        "git_status_failed",
        "Git tracked-file metadata could not be collected.",
    )?;
    if tracked_output.stdout_truncated {
        return Err(AppError::new(
            "git_status_bounds",
            "Git tracked-file metadata exceeded the safety limit.",
        ));
    }
    if !tracked_output.status.success() {
        return Err(AppError::new(
            "git_status_failed",
            "Git tracked-file metadata could not be collected.",
        ));
    }
    for record in tracked_output
        .stdout
        .split(|b| *b == 0)
        .filter(|x| !x.is_empty())
    {
        let path = parse_git_path(record)?;
        validate_git_path(root, &path)?;
        if is_ignored_path(&path) {
            continue;
        }
        let full = safe_git_path(root, &path)?;
        map.entry(path).or_insert_with(|| BaselineEntry {
            status: "  ".into(),
            hash: hash_file(&full),
            binary: is_binary_file(&full),
            previous_path: None,
        });
    }
    Ok(map)
}

fn git_head_oid(root: &Path) -> Result<Option<String>, AppError> {
    let output = run_bounded_git_command(
        Command::new("git")
            .args(["rev-parse", "--verify", "HEAD"])
            .current_dir(root),
        128,
        "git_status_failed",
        "Git baseline could not be collected.",
    )?;
    if output.stdout_truncated {
        return Err(AppError::new(
            "git_status_bounds",
            "Git baseline metadata exceeded the safety limit.",
        ));
    }
    if !output.status.success() {
        return Ok(None);
    }
    let oid = std::str::from_utf8(&output.stdout)
        .map_err(|_| AppError::new("git_status_failed", "Git baseline is invalid."))?
        .trim()
        .to_owned();
    if !(oid.len() == 40 || oid.len() == 64) || !oid.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AppError::new(
            "git_status_failed",
            "Git baseline is invalid.",
        ));
    }
    Ok(Some(oid))
}

fn git_renames(root: &Path, head_oid: &str) -> Result<HashMap<String, String>, AppError> {
    let output = run_bounded_git_command(
        Command::new("git")
            .args([
                "--literal-pathspecs",
                "diff",
                "--name-status",
                "-z",
                "--find-renames",
                "--no-ext-diff",
                "--no-textconv",
                head_oid,
                "--",
            ])
            .current_dir(root),
        MAX_GIT_METADATA_BYTES,
        "git_diff_failed",
        "Git change metadata could not be collected.",
    )?;
    if output.stdout_truncated {
        return Err(AppError::new(
            "git_diff_bounds",
            "Git change metadata exceeded the safety limit.",
        ));
    }
    if !output.status.success() {
        return Err(AppError::new(
            "git_diff_failed",
            "Git change metadata could not be collected.",
        ));
    }
    let records: Vec<&[u8]> = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
        .collect();
    let mut renames = HashMap::new();
    let mut index = 0;
    while index < records.len() {
        let status = std::str::from_utf8(records[index]).map_err(|_| {
            AppError::new("git_diff_failed", "Git change metadata is not valid UTF-8.")
        })?;
        index += 1;
        let path_count = if status.starts_with('R') || status.starts_with('C') {
            2
        } else {
            1
        };
        if records.len().saturating_sub(index) < path_count {
            return Err(AppError::new(
                "git_diff_failed",
                "Git change metadata is malformed.",
            ));
        }
        if path_count == 2 {
            let source = parse_git_path(records[index])?;
            let destination = parse_git_path(records[index + 1])?;
            validate_git_path(root, &source)?;
            validate_git_path(root, &destination)?;
            if status.starts_with('R')
                && !is_ignored_path(&source)
                && !is_ignored_path(&destination)
            {
                renames.insert(destination, source);
            }
        } else {
            let path = parse_git_path(records[index])?;
            validate_git_path(root, &path)?;
        }
        index += path_count;
    }
    Ok(renames)
}

fn collect_diff(
    root: &Path,
    baseline: &Baseline,
    path: &str,
    previous_path: Option<&str>,
    current: Option<&BaselineEntry>,
    limit: usize,
) -> Result<DiffPreview, AppError> {
    let old = previous_path
        .and_then(|source| baseline.entries.get(source))
        .or_else(|| baseline.entries.get(path));
    if current.is_some_and(|entry| entry.binary) || old.is_some_and(|entry| entry.binary) {
        return Ok(DiffPreview {
            text: String::new(),
            binary: true,
            truncated: false,
        });
    }
    if limit == 0 {
        return Ok(DiffPreview {
            text: String::new(),
            binary: false,
            truncated: true,
        });
    }

    let mut output = if let Some(head_oid) = baseline.head_oid.as_deref() {
        let mut command = Command::new("git");
        command.args([
            "--literal-pathspecs",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--unified=3",
            "--find-renames",
            head_oid,
            "--",
        ]);
        if let Some(source) = previous_path {
            command.arg(source);
        }
        command.arg(path).current_dir(root);
        let output = run_bounded_git_command(
            &mut command,
            limit.saturating_add(4),
            "git_diff_failed",
            "Git diff could not be collected.",
        )?;
        if !output.status.success() {
            return Err(AppError::new(
                "git_diff_failed",
                "Git diff could not be collected.",
            ));
        }
        Some(output)
    } else {
        None
    };

    if output
        .as_ref()
        .is_none_or(|output| output.stdout.is_empty())
        && current.is_some_and(|entry| entry.hash.is_some())
    {
        let mut command = Command::new("git");
        command
            .args([
                "--literal-pathspecs",
                "diff",
                "--no-index",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--unified=3",
                "--",
                "/dev/null",
            ])
            .arg(path)
            .current_dir(root);
        let untracked_output = run_bounded_git_command(
            &mut command,
            limit.saturating_add(4),
            "git_diff_failed",
            "Git diff could not be collected.",
        )?;
        if !(untracked_output.status.success() || untracked_output.status.code() == Some(1)) {
            return Err(AppError::new(
                "git_diff_failed",
                "Git diff could not be collected.",
            ));
        }
        output = Some(untracked_output);
    }

    match output {
        Some(output) => diff_preview_from_bytes(output.stdout, output.stdout_truncated, limit),
        None => Ok(DiffPreview {
            text: String::new(),
            binary: false,
            truncated: false,
        }),
    }
}

fn diff_preview_from_bytes(
    bytes: Vec<u8>,
    stream_truncated: bool,
    limit: usize,
) -> Result<DiffPreview, AppError> {
    if has_git_binary_marker(&bytes) {
        return Ok(DiffPreview {
            text: String::new(),
            binary: true,
            truncated: false,
        });
    }
    let kept = bytes.len().min(limit);
    let prefix = &bytes[..kept];
    let (text, utf8_truncated) = match std::str::from_utf8(prefix) {
        Ok(value) => (value, false),
        Err(error) if error.error_len().is_none() => (
            std::str::from_utf8(&prefix[..error.valid_up_to()]).map_err(|_| {
                AppError::new("git_diff_failed", "Git diff is not valid UTF-8 text.")
            })?,
            true,
        ),
        Err(_) => {
            return Ok(DiffPreview {
                text: String::new(),
                binary: true,
                truncated: false,
            })
        }
    };
    let text = text
        .chars()
        .filter(|character| !character.is_control() || matches!(character, '\n' | '\r' | '\t'))
        .collect();
    Ok(DiffPreview {
        text,
        binary: false,
        truncated: stream_truncated || bytes.len() > limit || utf8_truncated,
    })
}

fn has_git_binary_marker(bytes: &[u8]) -> bool {
    bytes.split(|byte| *byte == b'\n').any(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        line == b"GIT binary patch"
            || (line.starts_with(b"Binary files ")
                && line.ends_with(b" differ")
                && line[b"Binary files ".len()..line.len() - b" differ".len()]
                    .windows(b" and ".len())
                    .any(|window| window == b" and "))
    })
}

fn parse_git_path(bytes: &[u8]) -> Result<String, AppError> {
    std::str::from_utf8(bytes)
        .map(|path| path.replace('\\', "/"))
        .map_err(|_| {
            AppError::new(
                "git_status_failed",
                "Git metadata contains an unsupported path.",
            )
        })
}

fn validate_git_path(root: &Path, path: &str) -> Result<(), AppError> {
    if path.chars().any(char::is_control) {
        return Err(AppError::new(
            "git_status_failed",
            "Git metadata contains an unsupported path.",
        ));
    }
    validate_relative_path(path)?;
    safe_git_path(root, path).map(|_| ())
}

fn safe_git_path(root: &Path, path: &str) -> Result<std::path::PathBuf, AppError> {
    let full = root.join(path);
    let mut existing = full.as_path();
    loop {
        match std::fs::symlink_metadata(existing) {
            Ok(metadata) => {
                if is_reparse(&metadata) {
                    return Err(AppError::new(
                        "git_status_failed",
                        "Git status path is a reparse point.",
                    ));
                }
                let canonical = std::fs::canonicalize(existing).map_err(|_| {
                    AppError::new(
                        "git_status_failed",
                        "Git status path could not be resolved.",
                    )
                })?;
                if !canonical.starts_with(root)
                    || crate::policy::has_reparse_ancestor_between_public(root, existing)?
                {
                    return Err(AppError::new(
                        "git_status_failed",
                        "Git status path is outside the project root.",
                    ));
                }
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                existing = existing.parent().ok_or_else(|| {
                    AppError::new(
                        "git_status_failed",
                        "Git status path is outside the project root.",
                    )
                })?;
                if !existing.starts_with(root) {
                    return Err(AppError::new(
                        "git_status_failed",
                        "Git status path is outside the project root.",
                    ));
                }
            }
            Err(_) => {
                return Err(AppError::new(
                    "git_status_failed",
                    "Git status path metadata could not be read.",
                ))
            }
        }
    }
    Ok(full)
}
fn validate_relative_path(path: &str) -> Result<(), AppError> {
    let p = Path::new(path);
    if path.is_empty()
        || p.is_absolute()
        || p.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return Err(AppError::new(
            "git_status_failed",
            "Git status contains an unsafe path.",
        ));
    }
    Ok(())
}
struct BoundedGitOutput {
    status: std::process::ExitStatus,
    stdout: Vec<u8>,
    stdout_truncated: bool,
}

fn run_bounded_git_command(
    command: &mut Command,
    stdout_limit: usize,
    error_code: &str,
    error_message: &str,
) -> Result<BoundedGitOutput, AppError> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|_| AppError::new(error_code, error_message))?;
    let out = child.stdout.take();
    let err = child.stderr.take();
    let out_thread = std::thread::spawn(move || read_stream_bounded(out, stdout_limit));
    let err_thread = std::thread::spawn(move || read_stream_bounded(err, MAX_GIT_ERROR_BYTES));
    let status = child
        .wait()
        .map_err(|_| AppError::new(error_code, error_message))?;
    let (stdout, stdout_truncated) = out_thread.join().unwrap_or_default();
    let _ = err_thread.join();
    Ok(BoundedGitOutput {
        status,
        stdout,
        stdout_truncated,
    })
}

fn read_stream_bounded<R: std::io::Read>(stream: Option<R>, limit: usize) -> (Vec<u8>, bool) {
    let mut bytes = Vec::new();
    let mut truncated = false;
    if let Some(mut stream) = stream {
        let mut buffer = [0u8; 8192];
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => {
                    let remaining = limit.saturating_sub(bytes.len());
                    let keep = count.min(remaining);
                    bytes.extend_from_slice(&buffer[..keep]);
                    truncated |= count > keep;
                }
                Err(_) => {
                    truncated = true;
                    break;
                }
            }
        }
    }
    (bytes, truncated)
}
fn is_ignored_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        ".git"
            | "node_modules"
            | "target"
            | "library"
            | "temp"
            | "logs"
            | "obj"
            | "build"
            | "builds"
            | "dist"
            | ".vs"
    ) || lower == ".env"
        || lower.starts_with(".env.")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || lower.ends_with(".p12")
        || lower.ends_with(".pfx")
        || lower == "secrets.json"
        || lower.starts_with("credentials")
}

fn is_ignored_path(path: &str) -> bool {
    path.split('/').any(is_ignored_name)
}

fn is_ignored_preview_path(relative: &Path) -> bool {
    is_denied_project_path(relative)
}

fn is_binary_file(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !is_reparse(&metadata) => {}
        _ => return false,
    }
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(_) => return true,
    };
    let mut bytes = [0u8; 8192];
    let count = match file.read(&mut bytes) {
        Ok(count) => count,
        Err(_) => return true,
    };
    bytes[..count].contains(&0) || std::str::from_utf8(&bytes[..count]).is_err()
}

fn hash_file(path: &Path) -> Option<u64> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buffer).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Some(u64::from_le_bytes(hasher.finalize()[..8].try_into().ok()?))
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResultRecord {
    pub command_label: String,
    pub exit_code: i32,
    pub duration_ms: u64,
    pub summary: String,
    pub artifact_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_sha256: Option<String>,
}
pub(crate) const MAX_COMMAND_LABEL_CHARS: usize = 256;
pub(crate) const MAX_RESULT_SUMMARY_CHARS: usize = 4096;
impl ResultRecord {
    pub fn new(
        label: impl Into<String>,
        exit_code: i32,
        duration_ms: u64,
        summary: impl Into<String>,
        artifact_path: Option<String>,
    ) -> Self {
        Self {
            command_label: label
                .into()
                .chars()
                .filter(|character| !character.is_control())
                .take(MAX_COMMAND_LABEL_CHARS)
                .collect(),
            exit_code,
            duration_ms,
            summary: summary
                .into()
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_RESULT_SUMMARY_CHARS)
                .collect(),
            artifact_path: artifact_path.and_then(sanitize_artifact),
            artifact_sha256: None,
        }
    }
    pub fn with_artifact_sha256(mut self, artifact_sha256: Option<String>) -> Self {
        self.artifact_sha256 = artifact_sha256.filter(|value| {
            value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        self
    }
    pub fn is_success(&self) -> bool {
        self.exit_code == 0
    }
}

pub(crate) fn sanitize_artifact(value: String) -> Option<String> {
    if value.chars().any(char::is_control) {
        return None;
    }
    let normalized = value.replace('\\', "/");
    if normalized.starts_with('/')
        || normalized.starts_with("//")
        || normalized.len() >= 2 && normalized.as_bytes()[1] == b':'
    {
        return None;
    }
    if normalized
        .split('/')
        .any(|part| part.is_empty() || part == ".." || part == ".")
    {
        return None;
    }
    Some(normalized)
}
pub fn result_from_command(
    label: &str,
    command: &mut Command,
    artifact_path: Option<String>,
) -> Result<ResultRecord, AppError> {
    let started = Instant::now();
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|_| AppError::new("command_failed", "Command could not be started."))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_thread = std::thread::spawn(move || read_stream(stdout));
    let err_thread = std::thread::spawn(move || read_stream(stderr));
    let status = child
        .wait()
        .map_err(|_| AppError::new("command_failed", "Command could not be collected."))?;
    let (mut bytes, _) = out_thread.join().unwrap_or_default();
    let (err_bytes, _) = err_thread.join().unwrap_or_default();
    bytes.extend(err_bytes);
    let summary = String::from_utf8_lossy(&bytes)
        .chars()
        .filter(|c| !c.is_control())
        .take(4096)
        .collect::<String>();
    Ok(ResultRecord::new(
        label,
        status.code().unwrap_or(-1),
        started.elapsed().as_millis() as u64,
        summary,
        artifact_path,
    ))
}

fn read_stream<R: std::io::Read>(stream: Option<R>) -> (Vec<u8>, bool) {
    let mut bytes = Vec::new();
    let mut truncated = false;
    if let Some(mut s) = stream {
        let mut buffer = [0u8; 4096];
        loop {
            match s.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    let remaining = 4096usize.saturating_sub(bytes.len());
                    if bytes.len() < 4096 {
                        let keep = n.min(remaining);
                        bytes.extend_from_slice(&buffer[..keep]);
                    }
                    if n > remaining {
                        truncated = true;
                    }
                }
                Err(_) => break,
            }
        }
    }
    (bytes, truncated)
}

pub fn result_from_command_in_root(
    root: &CanonicalProjectRoot,
    label: &str,
    command: &mut Command,
    artifact_path: Option<&Path>,
) -> Result<ResultRecord, AppError> {
    let artifact = artifact_path
        .map(|path| {
            let raw = path
                .to_str()
                .ok_or_else(|| {
                    AppError::new("artifact_path_invalid", "Artifact path is not valid UTF-8.")
                })?
                .to_owned();
            let normalized = sanitize_artifact(raw).ok_or_else(|| {
                AppError::new(
                    "artifact_path_invalid",
                    "Artifact path is outside the project root.",
                )
            })?;
            let mut ancestor = root.as_path().join(&normalized);
            loop {
                match std::fs::symlink_metadata(&ancestor) {
                    Ok(metadata) => {
                        // A symlink/reparse point is rejected even when its target is
                        // missing; `Path::exists` would incorrectly treat that case as
                        // a deleted regular artifact and climb past the link.
                        if is_reparse(&metadata) {
                            return Err(AppError::new(
                                "artifact_path_invalid",
                                "Artifact path is outside the project root.",
                            ));
                        }
                        break;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        ancestor = ancestor
                            .parent()
                            .ok_or_else(|| {
                                AppError::new(
                                    "artifact_path_invalid",
                                    "Artifact path is outside the project root.",
                                )
                            })?
                            .to_path_buf();
                    }
                    Err(_) => {
                        return Err(AppError::new(
                            "artifact_path_invalid",
                            "Artifact path could not be validated.",
                        ));
                    }
                }
            }
            let canonical = std::fs::canonicalize(&ancestor).map_err(|_| {
                AppError::new(
                    "artifact_path_invalid",
                    "Artifact path could not be validated.",
                )
            })?;
            if !canonical.starts_with(root.as_path())
                || crate::policy::has_reparse_ancestor_between_public(root.as_path(), &ancestor)?
            {
                return Err(AppError::new(
                    "artifact_path_invalid",
                    "Artifact path is outside the project root.",
                ));
            }
            Ok::<String, AppError>(normalized)
        })
        .transpose()?;
    let mut result = result_from_command(label, command, artifact.clone())?;
    if let Some(relative) = artifact {
        result.artifact_sha256 = WorkspaceFiles::artifact_sha256(root, Path::new(&relative)).ok();
    }
    Ok(result)
}
