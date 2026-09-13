use super::{CheckEvidence, WorkPacket};
use crate::policy::CanonicalProjectRoot;
use crate::state::AppError;
use crate::tool_broker::canonical_project_relative_path;
use crate::workspace::WorkspaceFiles;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub fn packet_scope_violations(
    packet: &WorkPacket,
    changes: &[crate::workspace::ChangeRecord],
) -> Vec<String> {
    let allowed: BTreeSet<&str> = packet.allowed_paths.iter().map(String::as_str).collect();
    let mut violations = BTreeSet::new();
    for change in changes {
        if matches!(change.kind, crate::workspace::ChangeKind::PreExisting) {
            continue;
        }
        if !allowed.contains(change.path.as_str()) {
            violations.insert(change.path.clone());
        }
        if let Some(previous) = change.previous_path.as_deref() {
            if !allowed.contains(previous) {
                violations.insert(previous.to_owned());
            }
        }
    }
    violations.into_iter().collect()
}

pub fn packet_project_digest(
    root: &CanonicalProjectRoot,
    packet: &WorkPacket,
) -> Result<String, AppError> {
    let mut digest = Sha256::new();
    for relative in &packet.allowed_paths {
        let normalized = canonical_project_relative_path(relative, false)?
            .ok_or_else(|| AppError::new("packet_scope_invalid", "Packet path is invalid."))?;
        let path = root.as_path().join(&normalized);
        let canonical = std::fs::canonicalize(&path).map_err(|_| {
            AppError::new(
                "packet_digest_unavailable",
                "Packet scope could not be fingerprinted.",
            )
        })?;
        if !canonical.starts_with(root.as_path()) {
            return Err(AppError::new(
                "packet_scope_invalid",
                "Packet path resolves outside the project.",
            ));
        }
        let bytes = std::fs::read(&canonical).map_err(|_| {
            AppError::new(
                "packet_digest_unavailable",
                "Packet scope could not be fingerprinted.",
            )
        })?;
        digest.update(normalized.as_bytes());
        digest.update([0]);
        digest.update(bytes);
    }
    Ok(format!("{:x}", digest.finalize()))
}

pub fn check_evidence_from_broker_command(
    packet: &WorkPacket,
    attempt_id: &str,
    command: &str,
    exit_code: i32,
    project_digest: &str,
) -> Result<Option<CheckEvidence>, AppError> {
    let Some(encoded_check_id) = command.strip_prefix("run_project_check:") else {
        return Ok(None);
    };
    let check_id = serde_json::from_str::<String>(encoded_check_id)
        .unwrap_or_else(|_| encoded_check_id.to_string());
    if !packet
        .check_ids
        .iter()
        .any(|required| required == &check_id)
    {
        return Err(AppError::new(
            "packet_check_denied",
            "The observed check is outside the work packet contract.",
        ));
    }
    let evidence = if exit_code == 0 {
        CheckEvidence::success(&packet.id, attempt_id, check_id, project_digest)
    } else {
        CheckEvidence::failure(&packet.id, attempt_id, check_id, project_digest, exit_code)
    };
    Ok(Some(evidence))
}

pub fn recorded_artifact_sha256(
    root: &CanonicalProjectRoot,
    artifact_path: &str,
) -> Result<String, AppError> {
    let relative = canonical_project_relative_path(artifact_path, false)?
        .ok_or_else(|| AppError::new("artifact_path_invalid", "Artifact path is invalid."))?;
    WorkspaceFiles::artifact_sha256(root, std::path::Path::new(&relative))
}
