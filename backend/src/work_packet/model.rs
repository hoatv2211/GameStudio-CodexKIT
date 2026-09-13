use crate::state::AppError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PacketStatus {
    Draft,
    Ready,
    Running,
    #[serde(alias = "waiting_input")]
    WaitingInput,
    #[serde(alias = "waiting_approval")]
    WaitingApproval,
    Interrupted,
    Failed,
    Blocked,
    Cancelled,
    Completed,
    Verified,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PacketScopeEnforcement {
    #[default]
    PerFileBroker,
    ProjectRootSandbox,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkPacket {
    pub schema_version: u32,
    pub id: String,
    pub project_id: String,
    pub revision: u64,
    pub title: String,
    pub prompt: String,
    pub allowed_paths: Vec<String>,
    pub check_ids: Vec<String>,
    pub runtime: String,
    #[serde(default)]
    pub scope_enforcement: PacketScopeEnforcement,
    pub status: PacketStatus,
    #[serde(default = "default_reason_code")]
    pub reason_code: String,
    pub attempt_id: Option<String>,
    pub attempts: u32,
    pub last_sequence: u64,
    #[serde(default)]
    pub scope_violations: Vec<String>,
    pub evidence: Vec<CheckEvidence>,
}

fn default_reason_code() -> String {
    "packet_state_unknown".into()
}

impl WorkPacket {
    pub fn new(
        id: impl Into<String>,
        project_id: impl Into<String>,
        title: impl Into<String>,
        prompt: impl Into<String>,
        allowed_paths: Vec<String>,
        check_ids: Vec<String>,
        runtime: impl Into<String>,
    ) -> Self {
        let runtime = runtime.into();
        Self {
            schema_version: 1,
            id: id.into(),
            project_id: project_id.into(),
            revision: 1,
            title: title.into(),
            prompt: prompt.into(),
            allowed_paths,
            check_ids,
            scope_enforcement: if runtime == "codex-cli" {
                PacketScopeEnforcement::ProjectRootSandbox
            } else {
                PacketScopeEnforcement::PerFileBroker
            },
            runtime,
            status: PacketStatus::Draft,
            reason_code: "packet_draft".into(),
            attempt_id: None,
            attempts: 0,
            last_sequence: 0,
            scope_violations: Vec::new(),
            evidence: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckEvidence {
    pub packet_id: String,
    pub attempt_id: String,
    pub check_id: String,
    pub project_digest: String,
    pub exit_code: i32,
    pub input_digest: String,
}

impl CheckEvidence {
    pub fn success(
        packet_id: impl Into<String>,
        attempt_id: impl Into<String>,
        check_id: impl Into<String>,
        project_digest: impl Into<String>,
    ) -> Self {
        Self::with_exit(packet_id, attempt_id, check_id, project_digest, 0)
    }

    pub fn failure(
        packet_id: impl Into<String>,
        attempt_id: impl Into<String>,
        check_id: impl Into<String>,
        project_digest: impl Into<String>,
        exit_code: i32,
    ) -> Self {
        Self::with_exit(packet_id, attempt_id, check_id, project_digest, exit_code)
    }

    fn with_exit(
        packet_id: impl Into<String>,
        attempt_id: impl Into<String>,
        check_id: impl Into<String>,
        project_digest: impl Into<String>,
        exit_code: i32,
    ) -> Self {
        let project_digest = project_digest.into();
        Self {
            packet_id: packet_id.into(),
            attempt_id: attempt_id.into(),
            check_id: check_id.into(),
            input_digest: project_digest.clone(),
            project_digest,
            exit_code,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PacketEvent {
    #[serde(default)]
    pub event_id: String,
    pub packet_id: String,
    pub sequence: u64,
    pub kind: PacketEventKind,
}

impl PacketEvent {
    pub fn new(packet_id: impl Into<String>, sequence: u64, kind: PacketEventKind) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            packet_id: packet_id.into(),
            sequence,
            kind,
        }
    }

    pub fn with_event_id(mut self, event_id: impl Into<String>) -> Self {
        self.event_id = event_id.into();
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum PacketEventKind {
    AttemptStarted {
        attempt_id: String,
    },
    WaitingInput,
    WaitingApproval,
    ApprovalDenied,
    Resumed,
    AttemptEnded {
        success: bool,
        #[serde(default)]
        input_digest: Option<String>,
    },
    CheckObserved(CheckEvidence),
    ScopeViolated {
        paths: Vec<String>,
    },
    ScopeValidationFailed,
    Interrupted,
    Cancelled,
    RevisionInvalidated {
        revision: u64,
    },
}

pub fn packet_error(code: &'static str, message: &'static str) -> AppError {
    AppError::new(code, message)
}
