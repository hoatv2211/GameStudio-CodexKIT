use super::{PacketScopeEnforcement, PacketStatus, WorkPacket};
use crate::state::AppError;
use crate::tool_broker::{CheckId, ToolCall};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkPacketScope {
    allowed_paths: BTreeSet<String>,
    check_ids: BTreeSet<String>,
}

impl WorkPacketScope {
    pub fn from_packet(packet: &WorkPacket) -> Result<Self, AppError> {
        if packet.allowed_paths.is_empty() {
            return Err(AppError::new(
                "packet_scope_invalid",
                "Work packet has no enforceable file scope.",
            ));
        }
        Ok(Self {
            allowed_paths: packet.allowed_paths.iter().cloned().collect(),
            check_ids: packet.check_ids.iter().cloned().collect(),
        })
    }
}

pub fn ensure_packet_runtime_capability(packet: &WorkPacket) -> Result<(), AppError> {
    match (packet.runtime.as_str(), packet.scope_enforcement) {
        ("openai-compatible", PacketScopeEnforcement::PerFileBroker)
        | ("codex-cli", PacketScopeEnforcement::ProjectRootSandbox) => Ok(()),
        _ => Err(AppError::new(
            "packet_capability_unavailable",
            "The selected runtime cannot enforce the packet's declared scope contract.",
        )),
    }
}

pub fn validate_packet_start(
    packet: &WorkPacket,
    expected_revision: u64,
    session_project_id: &str,
    session_runtime: &str,
    allowed_states: &[PacketStatus],
) -> Result<(), AppError> {
    if packet.revision != expected_revision {
        return Err(AppError::new(
            "packet_revision",
            "Work packet revision is stale.",
        ));
    }
    if !allowed_states.contains(&packet.status) {
        return Err(AppError::new(
            "packet_state",
            "Work packet is not ready for a new attempt.",
        ));
    }
    ensure_packet_runtime_capability(packet)?;
    if packet.project_id != session_project_id || packet.runtime != session_runtime {
        return Err(AppError::new(
            "packet_binding",
            "Work packet and session bindings do not match.",
        ));
    }
    Ok(())
}

pub fn ensure_packet_tool_scope(scope: &WorkPacketScope, call: &ToolCall) -> Result<(), AppError> {
    match call {
        ToolCall::ReadProjectText(arguments) => {
            if scope.allowed_paths.contains(&arguments.path) {
                Ok(())
            } else {
                Err(AppError::new(
                    "packet_scope_denied",
                    "The requested file is outside the work packet scope.",
                ))
            }
        }
        ToolCall::WriteProjectText(arguments) => {
            if scope.allowed_paths.contains(&arguments.path) {
                Ok(())
            } else {
                Err(AppError::new(
                    "packet_scope_denied",
                    "The requested file is outside the work packet scope.",
                ))
            }
        }
        ToolCall::ListProjectFiles(arguments) => {
            let allowed = arguments
                .prefix
                .as_ref()
                .is_some_and(|prefix| scope.allowed_paths.contains(prefix));
            if allowed {
                Ok(())
            } else {
                Err(AppError::new(
                    "packet_scope_denied",
                    "Project enumeration is outside the work packet scope.",
                ))
            }
        }
        ToolCall::RunProjectCheck(arguments) => {
            let check_id = check_id_name(arguments.check_id);
            if scope.check_ids.contains(check_id) {
                Ok(())
            } else {
                Err(AppError::new(
                    "packet_check_denied",
                    "The requested check is outside the work packet contract.",
                ))
            }
        }
    }
}

fn check_id_name(check_id: CheckId) -> &'static str {
    match check_id {
        CheckId::GitStatus => "git_status",
        CheckId::CargoTestWorkspace => "cargo_test_workspace",
        CheckId::PythonUnittest => "python_unittest",
    }
}
