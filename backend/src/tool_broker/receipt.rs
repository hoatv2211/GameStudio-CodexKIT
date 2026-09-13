use crate::state::AppError;
use crate::storage::Storage;
use chrono::{DateTime, Utc};
use serde::Serialize;

pub const MAX_RECEIPT_FIELD_BYTES: usize = 512;
pub const MAX_RECEIPT_SUMMARY_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryArtifact {
    pub session_id: String,
    pub recovery_id: String,
    pub manifest: serde_json::Value,
    pub previous_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ToolReceipt {
    pub task_id: String,
    pub session_id: String,
    pub call_id: String,
    pub plan_digest: String,
    pub tool: String,
    pub path: Option<String>,
    pub decision: String,
    pub actor: String,
    pub timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub post_sha256: Option<String>,
    pub result_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timed_out: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancelled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

impl ToolReceipt {
    #[allow(clippy::too_many_arguments)]
    pub fn write(
        task_id: &str,
        session_id: &str,
        call_id: &str,
        plan_digest: &str,
        path: &str,
        timestamp: DateTime<Utc>,
        pre_sha256: Option<String>,
        post_sha256: Option<String>,
        result_code: &str,
        recovery_ref: Option<String>,
    ) -> Result<Self, AppError> {
        Ok(Self {
            task_id: bounded(task_id, MAX_RECEIPT_FIELD_BYTES)?,
            session_id: bounded(session_id, MAX_RECEIPT_FIELD_BYTES)?,
            call_id: bounded(call_id, MAX_RECEIPT_FIELD_BYTES)?,
            plan_digest: bounded(plan_digest, MAX_RECEIPT_FIELD_BYTES)?,
            tool: "write_project_text".into(),
            path: Some(bounded(path, MAX_RECEIPT_FIELD_BYTES)?),
            decision: "approved".into(),
            actor: "user".into(),
            timestamp: timestamp.to_rfc3339(),
            check_id: None,
            pre_sha256,
            post_sha256,
            result_code: bounded(result_code, MAX_RECEIPT_FIELD_BYTES)?,
            recovery_ref,
            exit_code: None,
            duration_ms: None,
            timed_out: None,
            cancelled: None,
            truncated: None,
            summary: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn activity(
        task_id: &str,
        session_id: &str,
        call_id: &str,
        plan_digest: &str,
        tool: &str,
        path: Option<&str>,
        check_id: Option<&str>,
        decision: &str,
        actor: &str,
        timestamp: DateTime<Utc>,
        result_code: &str,
        exit_code: Option<i32>,
        duration_ms: Option<u64>,
        timed_out: Option<bool>,
        cancelled: Option<bool>,
        truncated: Option<bool>,
    ) -> Result<Self, AppError> {
        Ok(Self {
            task_id: bounded(task_id, MAX_RECEIPT_FIELD_BYTES)?,
            session_id: bounded(session_id, MAX_RECEIPT_FIELD_BYTES)?,
            call_id: bounded(call_id, MAX_RECEIPT_FIELD_BYTES)?,
            plan_digest: bounded(plan_digest, MAX_RECEIPT_FIELD_BYTES)?,
            tool: bounded(tool, MAX_RECEIPT_FIELD_BYTES)?,
            path: path
                .map(|value| bounded(value, MAX_RECEIPT_FIELD_BYTES))
                .transpose()?,
            decision: bounded(decision, MAX_RECEIPT_FIELD_BYTES)?,
            actor: bounded(actor, MAX_RECEIPT_FIELD_BYTES)?,
            timestamp: timestamp.to_rfc3339(),
            check_id: check_id
                .map(|value| bounded(value, MAX_RECEIPT_FIELD_BYTES))
                .transpose()?,
            pre_sha256: None,
            post_sha256: None,
            result_code: bounded(result_code, MAX_RECEIPT_FIELD_BYTES)?,
            recovery_ref: None,
            exit_code,
            duration_ms,
            timed_out,
            cancelled,
            truncated,
            summary: None,
        })
    }

    pub fn to_json_line(&self) -> Result<Vec<u8>, AppError> {
        let bytes = serde_json::to_vec(self).map_err(|_| {
            AppError::new("tool_receipt_encode", "Tool receipt could not be encoded.")
        })?;
        if bytes.len() > MAX_RECEIPT_SUMMARY_BYTES {
            return Err(AppError::new(
                "tool_receipt_bounds",
                "Tool receipt exceeds the size limit.",
            ));
        }
        Ok(bytes)
    }
}

pub trait FilePersistence {
    fn persist_recovery(&self, artifact: &RecoveryArtifact) -> Result<(), AppError>;
    /// Durably reserve every receipt needed by an operation before file mutation.
    fn prepare_receipts(&self, receipts: &[ToolReceipt]) -> Result<(), AppError>;
    /// The final IO primitive must revalidate this rooted path immediately before replacement.
    fn atomic_replace_checked(
        &self,
        root: &std::path::Path,
        relative: &std::path::Path,
        expected_sha256: Option<&str>,
        content: &[u8],
        create_only: bool,
    ) -> Result<(), AppError>;
    fn restore_target(
        &self,
        root: &std::path::Path,
        relative: &std::path::Path,
        previous_text: Option<&str>,
        observed_post_sha256: &str,
        created: bool,
    ) -> Result<(), AppError> {
        let target = crate::policy::revalidate_final_file_target(
            root,
            relative,
            Some(observed_post_sha256),
            false,
        )
        .map_err(recovery_drift)?;
        if created {
            std::fs::remove_file(&target).map_err(|_| {
                AppError::new(
                    "tool_restore_failed",
                    "Created workspace file could not be restored.",
                )
            })?;
            if target.exists() {
                return Err(AppError::new(
                    "tool_restore_failed",
                    "Created workspace file was not removed during restoration.",
                ));
            }
            return Ok(());
        }
        let previous = previous_text.ok_or_else(|| {
            AppError::new("tool_restore_failed", "Recovery content is unavailable.")
        })?;
        self.atomic_replace_checked(
            root,
            relative,
            Some(observed_post_sha256),
            previous.as_bytes(),
            false,
        )
        .map_err(recovery_drift)?;
        let restored = std::fs::read_to_string(&target).map_err(|_| {
            AppError::new(
                "tool_restore_failed",
                "Workspace file could not be verified after restoration.",
            )
        })?;
        if restored != previous {
            return Err(AppError::new(
                "tool_restore_failed",
                "Workspace file restoration could not be verified.",
            ));
        }
        Ok(())
    }
}

fn recovery_drift(error: AppError) -> AppError {
    if error.code == "tool_hash_drift" {
        AppError::new(
            "tool_recovery_required",
            "Workspace target changed before recovery.",
        )
    } else {
        error
    }
}

impl FilePersistence for Storage {
    fn persist_recovery(&self, artifact: &RecoveryArtifact) -> Result<(), AppError> {
        self.write_tool_recovery(
            &artifact.session_id,
            &artifact.recovery_id,
            artifact.previous_text.as_deref(),
            &artifact.manifest,
        )
    }

    fn prepare_receipts(&self, receipts: &[ToolReceipt]) -> Result<(), AppError> {
        let session_id = receipts
            .first()
            .ok_or_else(|| AppError::new("tool_receipt_invalid", "Tool receipts are required."))?
            .session_id
            .as_str();
        if receipts
            .iter()
            .any(|receipt| receipt.session_id != session_id)
        {
            return Err(AppError::new(
                "tool_receipt_invalid",
                "Tool receipts disagree on session identity.",
            ));
        }
        let lines = receipts
            .iter()
            .map(ToolReceipt::to_json_line)
            .collect::<Result<Vec<_>, _>>()?;
        self.append_tool_receipts(session_id, &lines)
    }

    fn atomic_replace_checked(
        &self,
        root: &std::path::Path,
        relative: &std::path::Path,
        expected_sha256: Option<&str>,
        content: &[u8],
        create_only: bool,
    ) -> Result<(), AppError> {
        use std::io::Write;
        let target = crate::policy::revalidate_final_file_target(
            root,
            relative,
            expected_sha256,
            create_only,
        )?;
        let mode = if create_only {
            atomicwrites::DisallowOverwrite
        } else {
            atomicwrites::AllowOverwrite
        };
        atomicwrites::AtomicFile::new(target, mode)
            .write(|file| {
                file.write_all(content)?;
                file.sync_all()
            })
            .map_err(|_: atomicwrites::Error<std::io::Error>| {
                AppError::new(
                    "tool_atomic_replace_failed",
                    "Workspace file could not be replaced atomically.",
                )
            })
    }
}

fn bounded(value: &str, max: usize) -> Result<String, AppError> {
    if value.is_empty() || value.len() > max || value.chars().any(char::is_control) {
        return Err(AppError::new(
            "tool_receipt_invalid",
            "Tool receipt contains invalid data.",
        ));
    }
    Ok(value.to_owned())
}
