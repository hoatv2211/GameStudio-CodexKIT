use super::receipt::{FilePersistence, RecoveryArtifact, ToolReceipt};
use super::{ToolCall, ToolPlan};
use crate::policy::{
    is_denied_project_path, resolve_existing_regular_file, resolve_missing_regular_file,
    CanonicalProjectRoot,
};
use crate::state::AppError;
use crate::workspace::{FileEntry, WorkspaceFiles, MAX_TEXT_BYTES};
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

pub const MAX_TOOL_DIFF_BYTES: usize = 64 * 1024;
pub(crate) const RECEIPT_PATH_UNAVAILABLE: &str = "[path-unavailable]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReadResult {
    pub path: String,
    pub text: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiffPreview {
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileWriteRequest {
    pub task_id: String,
    pub session_id: String,
    pub call_id: String,
    pub plan_digest: String,
    pub path: String,
    pub content: String,
    pub expected_sha256: Option<String>,
    pub create_only: bool,
    pub approval_granted: bool,
    pub approved_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

impl FileWriteRequest {
    /// Constructed only by the backend from an approval-store-owned plan.
    pub fn from_approved_plan(
        plan: &ToolPlan,
        approved_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<Self, AppError> {
        let ToolCall::WriteProjectText(arguments) = &plan.call else {
            return Err(AppError::new(
                "tool_write_guard_invalid",
                "Tool plan is not a text write.",
            ));
        };
        Ok(Self {
            task_id: plan.task_id.clone(),
            session_id: plan.session_id.clone(),
            call_id: plan.call_id.clone(),
            plan_digest: plan.plan_digest.clone(),
            path: arguments.path.clone(),
            content: arguments.content.clone(),
            expected_sha256: arguments.expected_sha256.clone(),
            create_only: arguments.create_only == Some(true),
            approval_granted: true,
            approved_at,
            expires_at,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileWriteResult {
    pub path: String,
    pub pre_sha256: Option<String>,
    pub post_sha256: String,
    pub created: bool,
}

/// Task 5 supplies this from stored approval/cancellation state, never renderer input.
pub trait FileExecutionGate {
    fn check(&self, request: &FileWriteRequest) -> Result<DateTime<Utc>, AppError>;
}

pub struct FileBroker<P> {
    root: CanonicalProjectRoot,
    persistence: P,
}

impl<P> FileBroker<P>
where
    P: FilePersistence,
{
    pub fn new(root: CanonicalProjectRoot, persistence: P) -> Self {
        Self { root, persistence }
    }

    pub fn list(&self, prefix: &str, depth: u8) -> Result<Vec<FileEntry>, AppError> {
        if depth == 0 || depth > crate::tool_broker::MAX_LIST_DEPTH {
            return Err(AppError::new(
                "tool_list_bounds",
                "List depth is outside the allowed range.",
            ));
        }
        let prefix = canonical_project_relative_path(prefix, true)?;
        if prefix
            .as_deref()
            .is_some_and(|path| is_denied_project_path(Path::new(path)))
        {
            return Err(AppError::new(
                "workspace_path_denied",
                "Workspace path is not available for this operation.",
            ));
        }
        let prefix = prefix.unwrap_or_default();
        let mut entries =
            WorkspaceFiles::list_subtree(&self.root, Path::new(&prefix), depth as usize)?;
        entries.retain(|entry| !entry.path.is_empty());
        entries.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(entries)
    }

    pub fn read(&self, path: &str, approved: bool) -> Result<FileReadResult, AppError> {
        if !approved {
            return Err(AppError::new(
                "tool_approval_required",
                "Reading project text requires approval.",
            ));
        }
        let relative = canonical_project_relative_path(path, false)?.expect("required path");
        let target = resolve_existing_regular_file(&self.root, Path::new(&relative))?;
        let bytes = bounded_read(&target)?;
        if bytes.contains(&0) {
            return Err(AppError::new(
                "tool_file_not_text",
                "Workspace file is not UTF-8 text.",
            ));
        }
        let text = String::from_utf8(bytes).map_err(|_| {
            AppError::new("tool_file_not_text", "Workspace file is not UTF-8 text.")
        })?;
        Ok(FileReadResult {
            path: relative,
            sha256: sha256_bytes(text.as_bytes()),
            text,
        })
    }

    pub fn preview_write(&self, path: &str, content: &str) -> Result<FileDiffPreview, AppError> {
        if content.len() > MAX_TEXT_BYTES {
            return Err(AppError::new(
                "tool_write_bounds",
                "Write content exceeds the allowed size.",
            ));
        }
        let relative = canonical_project_relative_path(path, false)?.expect("required path");
        if is_denied_project_path(Path::new(&relative)) {
            return Err(AppError::new(
                "workspace_path_denied",
                "Workspace path is not available for this operation.",
            ));
        }
        let before = match resolve_existing_regular_file(&self.root, Path::new(&relative)) {
            Ok(target) => {
                let bytes = bounded_read(&target)?;
                if bytes.contains(&0) {
                    return Err(AppError::new(
                        "tool_file_not_text",
                        "Workspace file is not UTF-8 text.",
                    ));
                }
                String::from_utf8(bytes).map_err(|_| {
                    AppError::new("tool_file_not_text", "Workspace file is not UTF-8 text.")
                })?
            }
            Err(error) if error.code == "workspace_path_missing" => String::new(),
            Err(error) => return Err(error),
        };
        Ok(unified_diff(&relative, &before, content))
    }

    pub fn write_with_gate<G: FileExecutionGate>(
        &self,
        request: FileWriteRequest,
        gate: &G,
    ) -> Result<FileWriteResult, AppError> {
        self.write_inner(request, gate)
    }

    fn write_inner<G: FileExecutionGate>(
        &self,
        request: FileWriteRequest,
        gate: &G,
    ) -> Result<FileWriteResult, AppError> {
        let preflight = (|| {
            let now = gate.check(&request)?;
            validate_request(&request)?;
            validate_metadata(&request)?;
            let relative =
                canonical_project_relative_path(&request.path, false)?.expect("required path");
            let relative_path = Path::new(&relative);
            let (target, previous_text, pre_sha256, created) = if request.create_only {
                (
                    resolve_missing_regular_file(&self.root, relative_path)?,
                    None,
                    None,
                    true,
                )
            } else {
                let target = resolve_existing_regular_file(&self.root, relative_path)?;
                let bytes = bounded_read(&target)?;
                if bytes.contains(&0) {
                    return Err(AppError::new(
                        "tool_file_not_text",
                        "Workspace file is not UTF-8 text.",
                    ));
                }
                let previous = String::from_utf8(bytes).map_err(|_| {
                    AppError::new("tool_file_not_text", "Workspace file is not UTF-8 text.")
                })?;
                let actual = sha256_bytes(previous.as_bytes());
                if request.expected_sha256.as_deref() != Some(actual.as_str()) {
                    return Err(AppError::new(
                        "tool_hash_drift",
                        "Workspace file changed before replacement.",
                    ));
                }
                (target, Some(previous), Some(actual), false)
            };
            Ok((now, relative, target, previous_text, pre_sha256, created))
        })();
        let (now, relative, target, previous_text, pre_sha256, created) = match preflight {
            Ok(preflight) => preflight,
            Err(error) => {
                if request.approval_granted {
                    let receipt_path = canonical_project_relative_path(&request.path, false)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| RECEIPT_PATH_UNAVAILABLE.into());
                    let _ = self.append_terminal(
                        &request,
                        &receipt_path,
                        Utc::now(),
                        None,
                        None,
                        error.code.as_str(),
                    );
                }
                return Err(error);
            }
        };
        let relative_path = Path::new(&relative);
        let recovery_id = uuid::Uuid::new_v4().to_string();
        let recovery = RecoveryArtifact {
            session_id: request.session_id.clone(),
            recovery_id: recovery_id.clone(),
            manifest: serde_json::json!({
                "version": 1,
                "taskId": request.task_id,
                "callId": request.call_id,
                "path": relative,
                "created": created,
                "preSha256": pre_sha256,
                "restore": if created { "remove_created_file" } else { "restore_previous_text" },
            }),
            previous_text: previous_text.clone(),
        };
        // Recovery and a prepared attempt are committed before target mutation.
        if let Err(error) = self.persistence.persist_recovery(&recovery) {
            self.append_terminal(
                &request,
                &relative,
                now,
                pre_sha256.clone(),
                None,
                error.code.as_str(),
            )?;
            return Err(error);
        }
        let prepared = ToolReceipt::write(
            &request.task_id,
            &request.session_id,
            &request.call_id,
            &request.plan_digest,
            &relative,
            now,
            pre_sha256.clone(),
            None,
            "prepared",
            Some(recovery_id.clone()),
        )?;
        if let Err(error) = self.persistence.prepare_receipts(&[prepared]) {
            let _ = self.append_terminal(
                &request,
                &relative,
                now,
                pre_sha256.clone(),
                None,
                error.code.as_str(),
            );
            return Err(error);
        }
        // This live check is deliberately after every potentially slow persistence step.
        if let Err(error) = gate.check(&request) {
            self.append_terminal(
                &request,
                &relative,
                now,
                pre_sha256.clone(),
                None,
                error.code.as_str(),
            )?;
            return Err(error);
        }
        if let Err(error) = self.persistence.atomic_replace_checked(
            self.root.as_path(),
            relative_path,
            request.expected_sha256.as_deref(),
            request.content.as_bytes(),
            created,
        ) {
            self.append_terminal(
                &request,
                &relative,
                now,
                pre_sha256.clone(),
                None,
                error.code.as_str(),
            )?;
            return Err(error);
        }
        let post_sha256 = Self::sha256_file(&target)?;
        if post_sha256 != sha256_bytes(request.content.as_bytes()) {
            let error = AppError::new(
                "tool_post_write_hash_mismatch",
                "Workspace file hash could not be verified.",
            );
            return self.rollback_after_terminal_failure(
                &request,
                relative_path,
                &previous_text,
                &post_sha256,
                created,
                error,
            );
        }
        if let Err(error) = self.append_terminal(
            &request,
            &relative,
            now,
            pre_sha256.clone(),
            Some(post_sha256.clone()),
            "success",
        ) {
            return self.rollback_after_terminal_failure(
                &request,
                relative_path,
                &previous_text,
                &post_sha256,
                created,
                error,
            );
        }
        Ok(FileWriteResult {
            path: relative,
            pre_sha256,
            post_sha256,
            created,
        })
    }

    pub fn sha256_file(path: &Path) -> Result<String, AppError> {
        let bytes = bounded_read(path)?;
        Ok(sha256_bytes(&bytes))
    }

    fn append_terminal(
        &self,
        request: &FileWriteRequest,
        path: &str,
        now: DateTime<Utc>,
        pre_sha256: Option<String>,
        post_sha256: Option<String>,
        result_code: &str,
    ) -> Result<(), AppError> {
        let terminal = ToolReceipt::write(
            &request.task_id,
            &request.session_id,
            &request.call_id,
            &request.plan_digest,
            path,
            now,
            pre_sha256,
            post_sha256,
            result_code,
            None,
        )?;
        self.persistence.prepare_receipts(&[terminal])
    }

    fn rollback_after_terminal_failure(
        &self,
        request: &FileWriteRequest,
        relative: &Path,
        previous: &Option<String>,
        observed_post_sha256: &str,
        created: bool,
        terminal_error: AppError,
    ) -> Result<FileWriteResult, AppError> {
        self.persistence.restore_target(
            self.root.as_path(),
            relative,
            previous.as_deref(),
            observed_post_sha256,
            created,
        )?;
        let path = relative.to_string_lossy().replace('\\', "/");
        let _ = self.append_terminal(
            request,
            &path,
            Utc::now(),
            None,
            None,
            "rolled_back_persistence_failure",
        );
        Err(terminal_error)
    }
}

fn validate_request(request: &FileWriteRequest) -> Result<(), AppError> {
    if !request.approval_granted {
        return Err(AppError::new(
            "tool_approval_denied",
            "Tool approval was denied.",
        ));
    }
    if request.content.contains('\0')
        || request.content.len() > MAX_TEXT_BYTES
        || request.expected_sha256.is_some() == request.create_only
        || request.plan_digest.len() != 64
        || !request
            .plan_digest
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(AppError::new(
            "tool_write_guard_invalid",
            "Write request is invalid.",
        ));
    }
    if let Some(hash) = request.expected_sha256.as_deref() {
        if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(AppError::new(
                "tool_write_guard_invalid",
                "Write request is invalid.",
            ));
        }
    }
    Ok(())
}

fn validate_metadata(request: &FileWriteRequest) -> Result<(), AppError> {
    for value in [&request.task_id, &request.session_id, &request.call_id] {
        if value.is_empty()
            || value.len() > 200
            || matches!(value.as_str(), "." | "..")
            || value
                .chars()
                .any(|character| character.is_control() || matches!(character, '/' | '\\'))
        {
            return Err(AppError::new(
                "tool_context_invalid",
                "Tool execution metadata is invalid.",
            ));
        }
    }
    Ok(())
}

pub(crate) fn canonical_project_relative_path(
    value: &str,
    allow_root: bool,
) -> Result<Option<String>, AppError> {
    if value.len() > crate::tool_broker::MAX_PATH_BYTES || value.chars().any(char::is_control) {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace path is outside the project root.",
        ));
    }
    let normalized = value.replace('\\', "/");
    if normalized.starts_with('/') || normalized.starts_with("//") || normalized.contains(':') {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace path is outside the project root.",
        ));
    }
    let parts: Vec<_> = normalized
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.contains(&"..") {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace path is outside the project root.",
        ));
    }
    if parts.iter().any(|part| is_windows_device_component(part)) {
        return Err(AppError::new(
            "workspace_path_escape",
            "Workspace path is outside the project root.",
        ));
    }
    if parts.is_empty() {
        return if allow_root {
            Ok(None)
        } else {
            Err(AppError::new(
                "workspace_path_escape",
                "Workspace path is required.",
            ))
        };
    }
    Ok(Some(parts.join("/")))
}

fn is_windows_device_component(value: &str) -> bool {
    let stem = value
        .trim_end_matches([' ', '.'])
        .split('.')
        .next()
        .unwrap_or("");
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && matches!(upper.as_bytes()[3], b'1'..=b'9'))
}

fn bounded_read(path: &Path) -> Result<Vec<u8>, AppError> {
    let mut file = std::fs::File::open(path)
        .map_err(|_| AppError::new("workspace_read_failed", "Workspace file could not be read."))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take((MAX_TEXT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| AppError::new("workspace_read_failed", "Workspace file could not be read."))?;
    if bytes.len() > MAX_TEXT_BYTES {
        return Err(AppError::new(
            "tool_file_too_large",
            "Workspace file exceeds the text size limit.",
        ));
    }
    Ok(bytes)
}

fn sha256_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn unified_diff(path: &str, before: &str, after: &str) -> FileDiffPreview {
    let mut text = format!("--- {path}\n+++ {path}\n@@\n");
    for line in before.lines() {
        text.push('-');
        text.push_str(line);
        text.push('\n');
    }
    for line in after.lines() {
        text.push('+');
        text.push_str(line);
        text.push('\n');
    }
    if text.len() <= MAX_TOOL_DIFF_BYTES {
        return FileDiffPreview {
            text,
            truncated: false,
        };
    }
    let mut end = MAX_TOOL_DIFF_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    FileDiffPreview {
        text: text[..end].to_owned(),
        truncated: true,
    }
}
