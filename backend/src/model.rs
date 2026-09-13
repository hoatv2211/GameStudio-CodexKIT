//! Versioned wire models shared by the task runtime and persistence layer.

use serde::{Deserialize, Serialize};

pub const TASK_SCHEMA_VERSION: u32 = 1;
pub const WORKSPACE_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum TaskStatus {
    Idle,
    Queued,
    Running,
    WaitingInput,
    WaitingApproval,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalEventResolution {
    Approved,
    Denied,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CommandResultSource {
    Broker,
    Runtime,
}

impl TaskStatus {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::Interrupted
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum TaskEventKind {
    TaskStarted,
    AssistantDelta {
        text: String,
    },
    AssistantMessage {
        text: String,
    },
    ToolStarted {
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arguments_summary: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diff_preview: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        truncated: Option<bool>,
    },
    ToolFinished {
        label: String,
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diff_preview: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        truncated: Option<bool>,
    },
    ApprovalRequested {
        action: String,
        risk: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        approval_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        plan_digest: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expires_at: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target_paths: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview: Option<String>,
    },
    ApprovalResolved {
        approval_id: String,
        resolution: ApprovalEventResolution,
    },
    UserInputRequested {
        prompt: String,
    },
    FileChangeObserved {
        path: String,
        kind: String,
    },
    CommandResult {
        command: String,
        exit_code: i32,
        artifact_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        artifact_sha256: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        truncated: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<CommandResultSource>,
    },
    RuntimeWarning {
        code: String,
        message: String,
    },
    TaskCompleted,
    TaskFailed {
        code: String,
        message: String,
    },
    TaskCancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskEvent {
    pub schema_version: u32,
    pub task_id: String,
    pub session_id: String,
    pub sequence: u64,
    pub timestamp: String,
    pub runtime: String,
    pub kind: TaskEventKind,
}

impl TaskEventKind {
    pub fn is_cancellation(&self) -> bool {
        match self {
            Self::TaskCancelled => true,
            Self::TaskFailed { code, .. } => code == "task_cancelled",
            _ => false,
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::TaskCompleted | Self::TaskCancelled | Self::TaskFailed { .. }
        )
    }
}

impl TaskEvent {
    pub fn new(
        task_id: impl Into<String>,
        session_id: impl Into<String>,
        sequence: u64,
        timestamp: impl Into<String>,
        runtime: impl Into<String>,
        kind: TaskEventKind,
    ) -> Self {
        Self {
            schema_version: TASK_SCHEMA_VERSION,
            task_id: task_id.into(),
            session_id: session_id.into(),
            sequence,
            timestamp: timestamp.into(),
            runtime: runtime.into(),
            kind,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema_version != TASK_SCHEMA_VERSION {
            return Err("unsupported task event schema version");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::TaskEventKind;

    #[test]
    fn task_failed_with_task_cancelled_code_is_classified_as_cancellation() {
        assert!(TaskEventKind::TaskCancelled.is_cancellation());
        assert!(TaskEventKind::TaskFailed {
            code: "task_cancelled".into(),
            message: "The task was cancelled.".into(),
        }
        .is_cancellation());
        assert!(!TaskEventKind::TaskFailed {
            code: "provider_timeout".into(),
            message: "timed out".into(),
        }
        .is_cancellation());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub locale: String,
    pub safety_mode: String,
    pub default_runtime: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            locale: "en-US".into(),
            safety_mode: "governed_developer".into(),
            default_runtime: "codex-cli".into(),
        }
    }
}

impl Settings {
    pub fn is_valid(&self) -> bool {
        matches!(self.locale.as_str(), "en-US" | "vi-VN")
            && self.safety_mode == "governed_developer"
            && matches!(
                self.default_runtime.as_str(),
                "codex-cli" | "openai-compatible" | "hermes"
            )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionMetadata {
    pub id: String,
    pub created_at: String,
    pub updated_at: String,
    pub status: TaskStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionSnapshot {
    pub schema_version: u32,
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub runtime: String,
    pub locale: String,
    pub created_at: String,
    pub updated_at: String,
    pub status: TaskStatus,
    pub active_task_id: Option<String>,
    pub thread_id: Option<String>,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub pinned_at: Option<String>,
    #[serde(default)]
    pub unread: bool,
    #[serde(default)]
    pub archived_at: Option<String>,
    #[serde(default)]
    pub forked_from_session_id: Option<String>,
    #[serde(default)]
    pub pending_fork_thread_id: Option<String>,
    pub messages: Vec<crate::runtime::ProviderChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionIndex {
    pub schema_version: u32,
    pub sessions: Vec<SessionMetadata>,
}

impl Default for SessionIndex {
    fn default() -> Self {
        Self {
            schema_version: WORKSPACE_SCHEMA_VERSION,
            sessions: Vec::new(),
        }
    }
}
