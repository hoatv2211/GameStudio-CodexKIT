//! Application facade. No renderer, Tauri, or generic I/O command belongs here.
use crate::model::{
    ApprovalEventResolution, SessionIndex, SessionMetadata, SessionSnapshot, Settings, TaskEvent,
    TaskEventKind, TaskStatus,
};
use crate::runtime::{
    CodexCliAdapter, EventSink, ProviderChatAdapter, ProviderChatMessage, ProviderChatRequest,
    ProviderToolBroker, ProviderToolInvocation, ProviderToolResult, RuntimeAdapter, RuntimeHandle,
    RuntimeRequest,
};
use crate::schedules::{
    ScheduleCadence, ScheduleScope, ScheduledTaskIndex, ScheduledTaskRecord, ScheduledTaskStatus,
    ScheduledTaskView, MAX_SCHEDULES,
};
pub use crate::skill_catalog::SkillCatalogEntry;
use crate::state::{
    self, AppError, IdeaBrief, IdeaInput, ProjectRecord, ProviderInput, ProviderPreset, Workspace,
    WorkspaceStore,
};
use crate::storage::{Storage, StorageOwner};
use crate::workspace::{
    Baseline, ChangeCollector, ChangeRecord, FileEntry, ListFilesRequest, ResultRecord,
    TextPreview, WorkspaceFiles,
};
use crate::{
    mcp,
    policy::{CanonicalProjectRoot, WorkspacePolicy},
    project, provider,
    tool_broker::{
        canonical_project_relative_path, ApprovalChoice, ApprovalPoll, ApprovalStore,
        CheckCancellation, FileBroker, FileExecutionGate, FilePersistence, FileWriteRequest,
        ToolCall, ToolPlan, ToolPlanInput, ToolReceipt, WriterLease, RECEIPT_PATH_UNAVAILABLE,
    },
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

macro_rules! request {
    ($name:ident { $($field:ident: $ty:ty),* $(,)? }) => {
        #[derive(Debug, Clone, Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        pub struct $name { $(pub $field: $ty),* }
    }
}
request!(CreateSessionRequest {
    project_id: String,
    title: String,
    runtime: String,
    locale: String
});
request!(SessionRequest { session_id: String });
request!(UpdateSessionRequest {
    session_id: String,
    expected_revision: u64,
    mutation: SessionMutation
});
request!(ForkSessionRequest {
    source_session_id: String,
    expected_revision: u64
});
request!(DeleteSessionRequest {
    session_id: String,
    expected_revision: u64
});
request!(CancelTaskRequest { task_id: String });
request!(RespondToolApprovalRequest {
    approval_id: String,
    task_id: String,
    session_id: String,
    project_id: String,
    plan_digest: String,
    revision: u64,
    choice: String
});
request!(ProjectFilesRequest { project_id: String });
request!(ReadProjectFileRequest {
    project_id: String,
    path: String
});
request!(RegisterProjectRequest { path: String });
request!(UpdateSettingsRequest {
    locale: String,
    safety_mode: String,
    default_runtime: String
});
request!(ProviderProbeInput { base_url: String, model: String, credential: Option<String>, generation_probe: Option<bool> });
request!(McpProbeInput { endpoint: String, project_id: Option<String> });
request!(StartTaskRequest { session_id: String, prompt: String, model: Option<String>, provider_id: Option<String>, credential: Option<String>, skill_ids: Option<Vec<String>> });
request!(CreateWorkPacketRequest {
    project_id: String,
    title: String,
    prompt: String,
    allowed_paths: Vec<String>,
    check_ids: Vec<String>,
    runtime: String
});
request!(WorkPacketRequest {
    project_id: String,
    packet_id: String
});
request!(ListWorkPacketsRequest { project_id: String });
request!(ReadPacketArtifactRequest {
    project_id: String,
    packet_id: String,
    session_id: String,
    artifact_path: String
});
request!(StartWorkPacketRequest {
    project_id: String,
    packet_id: String,
    expected_revision: u64,
    session_id: String,
    model: Option<String>,
    provider_id: Option<String>,
    credential: Option<String>,
    skill_ids: Option<Vec<String>>
});
request!(VerifyWorkPacketRequest {
    project_id: String,
    packet_id: String,
    expected_revision: u64,
    session_id: String
});
request!(CreateScheduledTaskRequest {
    title: String,
    prompt: String,
    cadence: ScheduleCadence,
    enabled: bool,
    scope: ScheduleScope,
    runtime: String
});
request!(UpdateScheduledTaskRequest {
    id: String,
    expected_revision: u64,
    title: Option<String>,
    prompt: Option<String>,
    cadence: Option<ScheduleCadence>,
    enabled: Option<bool>,
    scope: Option<ScheduleScope>,
    runtime: Option<String>
});
request!(CancelScheduledTaskRequest {
    id: String,
    expected_revision: u64
});

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum SessionMutation {
    Rename { title: String },
    SetPinned { pinned: bool },
    SetUnread { unread: bool },
    SetArchived { archived: bool },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    #[serde(flatten)]
    pub workspace: Workspace,
    pub settings: Settings,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub id: String,
    pub status: String,
    pub code: String,
    pub tools_available: bool,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendHealthSnapshot {
    pub source: BackendHealthSource,
    pub observed_at: String,
    pub storage: StorageHealth,
    pub queue: QueueHealth,
    pub policy: PolicyHealth,
    pub provider_configured: Option<bool>,
    pub runtimes: Vec<RuntimeInfo>,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BackendHealthSource {
    Native,
    Preview,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum HealthAvailability {
    Ready,
    Limited,
    Unavailable,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StorageHealthCode {
    StorageReady,
    StorageMissing,
    StorageUnreadable,
    StorageCorrupt,
    StorageVersion,
    StorageLimited,
    PreviewUnavailable,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OwnerLockState {
    Held,
    Unavailable,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum QueueState {
    Idle,
    Active,
    Unavailable,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PolicyHealthCode {
    PolicyReady,
    PolicyUnavailable,
    PreviewUnavailable,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StorageHealth {
    pub status: HealthAvailability,
    pub code: StorageHealthCode,
    pub schema_version: Option<u32>,
    pub owner_lock: OwnerLockState,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QueueHealth {
    pub state: QueueState,
    pub active_task_count: Option<u16>,
    pub queued_count: Option<u16>,
    pub running_count: Option<u16>,
    pub waiting_input_count: Option<u16>,
    pub waiting_approval_count: Option<u16>,
    pub interrupted_count: Option<u16>,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PolicyHealth {
    pub status: HealthAvailability,
    pub code: PolicyHealthCode,
    pub mode: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStarted {
    pub task_id: String,
    pub session_id: String,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub runtime: String,
    pub locale: String,
    pub status: TaskStatus,
    pub active_task_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub revision: u64,
    pub pinned_at: Option<String>,
    pub unread: bool,
    pub archived_at: Option<String>,
    pub forked_from_session_id: Option<String>,
    pub messages: Vec<ProviderChatMessage>,
}
impl From<&SessionSnapshot> for SessionView {
    fn from(s: &SessionSnapshot) -> Self {
        Self {
            id: s.id.clone(),
            project_id: s.project_id.clone(),
            title: s.title.clone(),
            runtime: s.runtime.clone(),
            locale: s.locale.clone(),
            status: s.status.clone(),
            active_task_id: s.active_task_id.clone(),
            created_at: s.created_at.clone(),
            updated_at: s.updated_at.clone(),
            revision: s.revision,
            pinned_at: s.pinned_at.clone(),
            unread: s.unread,
            archived_at: s.archived_at.clone(),
            forked_from_session_id: s.forked_from_session_id.clone(),
            messages: s.messages.clone(),
        }
    }
}

#[derive(Clone)]
struct SessionState {
    snapshot: SessionSnapshot,
    sequence: u64,
    baseline: Option<Baseline>,
    results: Vec<ResultRecord>,
    delta: String,
}
struct Core {
    storage: Storage,
    sessions: HashMap<String, SessionState>,
    schedules: Vec<ScheduledTaskRecord>,
}
impl Core {
    fn check(&self) -> Result<(), AppError> {
        Ok(())
    }
    fn queue_health(&self) -> QueueHealth {
        let mut queued = 0usize;
        let mut running = 0usize;
        let mut waiting_input = 0usize;
        let mut waiting_approval = 0usize;
        let mut interrupted = 0usize;
        for session in self.sessions.values() {
            match session.snapshot.status {
                TaskStatus::Queued => queued += 1,
                TaskStatus::Running => running += 1,
                TaskStatus::WaitingInput => waiting_input += 1,
                TaskStatus::WaitingApproval => waiting_approval += 1,
                TaskStatus::Interrupted => interrupted += 1,
                _ => {}
            }
        }
        let counts = (
            u16::try_from(queued),
            u16::try_from(running),
            u16::try_from(waiting_input),
            u16::try_from(waiting_approval),
            u16::try_from(interrupted),
        );
        let (Ok(queued), Ok(running), Ok(waiting_input), Ok(waiting_approval), Ok(interrupted)) =
            counts
        else {
            return unavailable_queue_health();
        };
        let Some(active_task_count) = queued
            .checked_add(running)
            .and_then(|count| count.checked_add(waiting_input))
            .and_then(|count| count.checked_add(waiting_approval))
        else {
            return unavailable_queue_health();
        };
        QueueHealth {
            state: if active_task_count == 0 {
                QueueState::Idle
            } else {
                QueueState::Active
            },
            active_task_count: Some(active_task_count),
            queued_count: Some(queued),
            running_count: Some(running),
            waiting_input_count: Some(waiting_input),
            waiting_approval_count: Some(waiting_approval),
            interrupted_count: Some(interrupted),
        }
    }
    fn persist(&self, id: &str) -> Result<(), AppError> {
        let session = self.sessions.get(id).ok_or_else(missing_session)?;
        let index = SessionIndex {
            schema_version: 2,
            sessions: self
                .sessions
                .values()
                .map(|s| SessionMetadata {
                    id: s.snapshot.id.clone(),
                    created_at: s.snapshot.created_at.clone(),
                    updated_at: s.snapshot.updated_at.clone(),
                    status: s.snapshot.status.clone(),
                })
                .collect(),
        };
        self.storage
            .persist_session_bundle(&session.snapshot, &session.results, &index)
    }
    fn accept(&mut self, event: &TaskEvent) -> Result<bool, AppError> {
        self.check()?;
        let current = self
            .sessions
            .get(&event.session_id)
            .ok_or_else(missing_session)?;
        if current.snapshot.active_task_id.as_deref() != Some(&event.task_id)
            || event.sequence <= current.sequence
            || current.snapshot.status.is_terminal()
        {
            return Ok(false);
        }
        let mut candidate = current.clone();
        let s = &mut candidate;
        s.sequence = event.sequence;
        s.snapshot.updated_at = event.timestamp.clone();
        match &event.kind {
            TaskEventKind::TaskStarted => s.snapshot.status = TaskStatus::Running,
            TaskEventKind::ApprovalRequested { .. } => {
                s.snapshot.status = TaskStatus::WaitingApproval
            }
            TaskEventKind::ApprovalResolved { .. } => s.snapshot.status = TaskStatus::Running,
            TaskEventKind::UserInputRequested { .. } => {
                s.snapshot.status = TaskStatus::WaitingInput
            }
            TaskEventKind::AssistantDelta { text } => {
                if s.delta.len().saturating_add(text.len()) > 256 * 1024 {
                    return Err(AppError::new(
                        "message_bounds",
                        "Message exceeds safety limits.",
                    ));
                }
                s.delta.push_str(text);
            }
            TaskEventKind::AssistantMessage { text } => {
                s.delta = text.clone();
            }
            TaskEventKind::CommandResult {
                command,
                exit_code,
                artifact_path,
                artifact_sha256,
                duration_ms,
                summary,
                source,
                ..
            } => {
                if s.results.len() >= 1000 {
                    return Err(AppError::new(
                        "result_bounds",
                        "Results exceed safety limits.",
                    ));
                }
                let (duration_ms, summary, artifact_path, artifact_sha256) =
                    if *source == Some(crate::model::CommandResultSource::Broker) {
                        (
                            duration_ms.unwrap_or(0),
                            summary
                                .clone()
                                .unwrap_or_else(|| "Broker-observed command result.".into()),
                            artifact_path.clone(),
                            artifact_sha256.clone(),
                        )
                    } else {
                        // Runtime-reported artifact paths are not verified file evidence.
                        (
                            0,
                            "Runtime-reported command; regression evidence unverified.".into(),
                            None,
                            None,
                        )
                    };
                s.results.push(
                    ResultRecord::new(command, *exit_code, duration_ms, summary, artifact_path)
                        .with_artifact_sha256(artifact_sha256),
                );
            }
            TaskEventKind::TaskCompleted => s.snapshot.status = TaskStatus::Completed,
            TaskEventKind::TaskFailed { code, .. } if code == "task_cancelled" => {
                s.snapshot.status = TaskStatus::Cancelled
            }
            TaskEventKind::TaskFailed { .. } => s.snapshot.status = TaskStatus::Failed,
            TaskEventKind::TaskCancelled => s.snapshot.status = TaskStatus::Cancelled,
            _ => {}
        }
        if s.snapshot.status.is_terminal() && !s.delta.is_empty() {
            s.snapshot.messages.push(ProviderChatMessage {
                role: "assistant".into(),
                content: std::mem::take(&mut s.delta),
            });
        }
        // The event log is the commit record. Atomic replacement prevents partial
        // JSONL writes; recovery replays a valid committed event if projections
        // are stale after a crash or write failure.
        self.storage.append_event(event)?;
        let index = self.session_index(Some((&event.session_id, &s.snapshot)));
        self.storage
            .persist_session_bundle(&s.snapshot, &s.results, &index)?;
        self.sessions.insert(event.session_id.clone(), candidate);
        Ok(true)
    }

    fn session_index(&self, replacement: Option<(&str, &SessionSnapshot)>) -> SessionIndex {
        SessionIndex {
            schema_version: 2,
            sessions: self
                .sessions
                .values()
                .map(|s| {
                    let snapshot = replacement
                        .filter(|(id, _)| s.snapshot.id == **id)
                        .map(|(_, snapshot)| snapshot)
                        .unwrap_or(&s.snapshot);
                    SessionMetadata {
                        id: snapshot.id.clone(),
                        created_at: snapshot.created_at.clone(),
                        updated_at: snapshot.updated_at.clone(),
                        status: snapshot.status.clone(),
                    }
                })
                .collect(),
        }
    }

    fn quarantine_task(&mut self, event: &TaskEvent) -> TaskEvent {
        let error = AppError::new(
            "task_persistence_failed",
            "Task stopped because its state could not be persisted.",
        );
        if let Some(session) = self.sessions.get_mut(&event.session_id) {
            session.snapshot.status = TaskStatus::Failed;
        }
        TaskEvent::new(
            &event.task_id,
            &event.session_id,
            event.sequence,
            now(),
            &event.runtime,
            TaskEventKind::TaskFailed {
                code: error.code,
                message: error.message,
            },
        )
    }
}

type BrokerEventSink = Arc<dyn Fn(TaskEvent) -> Result<(), AppError> + Send + Sync + 'static>;

/// Backend-owned provider tool facade.  It is deliberately constructed per
/// task so a provider can never select a different project, session, or task
/// identity through tool arguments.
struct BackendToolBroker {
    state_root: PathBuf,
    project_root: CanonicalProjectRoot,
    project_id: String,
    task_id: String,
    session_id: String,
    runtime: String,
    packet_scope: Option<crate::work_packet::WorkPacketScope>,
    approval_store: Arc<ApprovalStore>,
    writer_lease: Arc<Mutex<WriterLease>>,
    check_tasks: Arc<Mutex<HashSet<String>>>,
    cancelled_tasks: Arc<Mutex<HashSet<String>>>,
    emit: BrokerEventSink,
}

struct BrokerExecutionGate {
    task_id: String,
    cancelled_tasks: Arc<Mutex<HashSet<String>>>,
}

#[derive(Default)]
struct ReceiptOutcome {
    exit_code: Option<i32>,
    duration_ms: Option<u64>,
    timed_out: Option<bool>,
    cancelled: Option<bool>,
    truncated: Option<bool>,
}

impl FileExecutionGate for BrokerExecutionGate {
    fn check(&self, request: &FileWriteRequest) -> Result<DateTime<Utc>, AppError> {
        if self
            .cancelled_tasks
            .lock()
            .map_err(|_| lock_error())?
            .contains(&self.task_id)
        {
            return Err(AppError::new("task_cancelled", "The task was cancelled."));
        }
        if request.task_id != self.task_id {
            return Err(AppError::new(
                "tool_context_invalid",
                "Tool execution metadata is invalid.",
            ));
        }
        let now = Utc::now();
        if now >= request.expires_at {
            return Err(AppError::new("approval_expired", "Tool approval expired."));
        }
        Ok(now)
    }
}

impl BackendToolBroker {
    fn is_cancelled(&self) -> bool {
        self.cancelled_tasks
            .lock()
            .map(|tasks| tasks.contains(&self.task_id))
            .unwrap_or(true)
    }

    fn event(&self, kind: TaskEventKind) -> TaskEvent {
        // The backend event router assigns the next durable sequence.  A zero
        // sequence here prevents this sidecar from trusting provider sequence
        // numbers or colliding with runtime-generated events.
        TaskEvent::new(
            self.task_id.clone(),
            self.session_id.clone(),
            0,
            now(),
            self.runtime.clone(),
            kind,
        )
    }

    fn emit(&self, kind: TaskEventKind) -> Result<(), AppError> {
        (self.emit)(self.event(kind))
    }

    fn persist_activity_receipt(
        &self,
        plan: &ToolPlan,
        decision: &str,
        actor: &str,
        result_code: &str,
        outcome: &ReceiptOutcome,
    ) -> Result<(), AppError> {
        let (path, check_id) = receipt_subject(plan);
        let receipt = ToolReceipt::activity(
            &plan.task_id,
            &plan.session_id,
            &plan.call_id,
            &plan.plan_digest,
            plan.tool_name.as_str(),
            path.as_deref(),
            check_id,
            decision,
            actor,
            Utc::now(),
            result_code,
            outcome.exit_code,
            outcome.duration_ms,
            outcome.timed_out,
            outcome.cancelled,
            outcome.truncated,
        )?;
        Storage::new(&self.state_root).prepare_receipts(&[receipt])
    }

    fn persist_stopped_receipt(
        &self,
        plan: &ToolPlan,
        decision: &str,
        result_code: &str,
    ) -> Result<(), AppError> {
        self.persist_activity_receipt(
            plan,
            decision,
            "system",
            result_code,
            &ReceiptOutcome {
                timed_out: (result_code == "approval_expired").then_some(false),
                cancelled: (result_code == "task_cancelled").then_some(true),
                ..ReceiptOutcome::default()
            },
        )
    }

    fn plan_preview(&self, plan: &ToolPlan) -> Result<(Option<String>, Option<bool>), AppError> {
        match &plan.call {
            ToolCall::ReadProjectText(arguments) => {
                Ok((Some(format!("Read {}", arguments.path)), None))
            }
            ToolCall::WriteProjectText(arguments) => {
                let file_broker =
                    FileBroker::new(self.project_root.clone(), Storage::new(&self.state_root));
                let preview = file_broker.preview_write(&arguments.path, &arguments.content)?;
                Ok((Some(preview.text), Some(preview.truncated)))
            }
            ToolCall::RunProjectCheck(arguments) => Ok((
                Some(format!(
                    "Run project check {}",
                    serde_json::to_string(&arguments.check_id).unwrap_or_else(|_| "check".into())
                )),
                None,
            )),
            ToolCall::ListProjectFiles(_) => Ok((None, None)),
        }
    }

    fn wait_for_approval(
        &self,
        pending: &crate::tool_broker::PendingApproval,
        plan: &ToolPlan,
    ) -> Result<ApprovalDecisionResult, AppError> {
        loop {
            if self.is_cancelled() {
                return Err(AppError::new("task_cancelled", "The task was cancelled."));
            }
            match self
                .approval_store
                .poll(&pending.approval_id, &self.task_id, Utc::now())
            {
                Ok(ApprovalPoll::Pending(_)) => {
                    thread::sleep(Duration::from_millis(40));
                }
                Ok(ApprovalPoll::Resolved(resolution)) => {
                    let approved = matches!(
                        resolution,
                        crate::tool_broker::ApprovalResolution::Approved(_)
                    );
                    return Ok(ApprovalDecisionResult {
                        plan: match resolution {
                            crate::tool_broker::ApprovalResolution::Approved(plan)
                            | crate::tool_broker::ApprovalResolution::Denied(plan) => plan,
                        },
                        approved,
                        code: None,
                    });
                }
                Err(error) if error.code == "approval_expired" => {
                    return Ok(ApprovalDecisionResult {
                        plan: plan.clone(),
                        approved: false,
                        code: Some(error.code),
                    });
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn execute(
        &self,
        plan: ToolPlan,
        preview: Option<String>,
        preview_truncated: Option<bool>,
        approved_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> ProviderToolResult {
        if self.is_cancelled() {
            if let Err(error) = self.persist_stopped_receipt(&plan, "cancelled", "task_cancelled") {
                return ProviderToolResult::failed(error.code, error.message);
            }
            return ProviderToolResult::failed("task_cancelled", "The task was cancelled.");
        }
        if Utc::now() >= expires_at {
            if let Err(error) = self.persist_stopped_receipt(&plan, "expired", "approval_expired") {
                return ProviderToolResult::failed(error.code, error.message);
            }
            return ProviderToolResult::failed("approval_expired", "Tool approval expired.");
        }
        let started = std::time::Instant::now();
        let summary = tool_arguments_summary(&plan);
        if let Err(error) = self.emit(TaskEventKind::ToolStarted {
            label: plan.tool_name.as_str().into(),
            call_id: Some(plan.call_id.clone()),
            tool_name: Some(plan.tool_name.as_str().into()),
            arguments_summary: Some(summary),
            diff_preview: preview.clone(),
            truncated: preview_truncated,
        }) {
            return ProviderToolResult::failed(error.code, error.message);
        }
        if self.is_cancelled() {
            if let Err(error) = self.persist_stopped_receipt(&plan, "cancelled", "task_cancelled") {
                return ProviderToolResult::failed(error.code, error.message);
            }
            return ProviderToolResult::failed("task_cancelled", "The task was cancelled.");
        }
        let receipt_owned_by_file_write = matches!(plan.call, ToolCall::WriteProjectText(_));
        let (execution_decision, execution_actor) = if plan.requires_approval() {
            ("approved", "user")
        } else {
            ("auto_allowed", "policy")
        };
        if !receipt_owned_by_file_write {
            if let Err(error) = self.persist_activity_receipt(
                &plan,
                execution_decision,
                execution_actor,
                "prepared",
                &ReceiptOutcome::default(),
            ) {
                return ProviderToolResult::failed(error.code, error.message);
            }
            if self.is_cancelled() {
                if let Err(error) =
                    self.persist_stopped_receipt(&plan, "cancelled", "task_cancelled")
                {
                    return ProviderToolResult::failed(error.code, error.message);
                }
                return ProviderToolResult::failed("task_cancelled", "The task was cancelled.");
            }
            if Utc::now() >= expires_at {
                if let Err(error) =
                    self.persist_stopped_receipt(&plan, "expired", "approval_expired")
                {
                    return ProviderToolResult::failed(error.code, error.message);
                }
                return ProviderToolResult::failed("approval_expired", "Tool approval expired.");
            }
        }
        let mut receipt_outcome = ReceiptOutcome::default();
        let outcome = match &plan.call {
            ToolCall::ListProjectFiles(arguments) => {
                let depth = arguments.depth.unwrap_or(1);
                FileBroker::new(self.project_root.clone(), Storage::new(&self.state_root))
                    .list(arguments.prefix.as_deref().unwrap_or_default(), depth)
                    .and_then(|entries| {
                        serde_json::to_value(entries).map_err(|_| {
                            AppError::new(
                                "tool_result_invalid",
                                "Tool result could not be encoded.",
                            )
                        })
                    })
            }
            ToolCall::ReadProjectText(arguments) => {
                FileBroker::new(self.project_root.clone(), Storage::new(&self.state_root))
                    .read(&arguments.path, true)
                    .and_then(|result| {
                        plan.verify_read_binding(self.project_root.as_path(), &result.sha256)?;
                        Ok(result)
                    })
                    .map(|result| {
                        json!({
                            "path": result.path,
                            "text": result.text,
                            "sha256": result.sha256,
                        })
                    })
            }
            ToolCall::WriteProjectText(_) => {
                let lease_result = self
                    .writer_lease
                    .lock()
                    .map_err(|_| lock_error())
                    .and_then(|mut lease| lease.acquire(&self.project_id, &self.task_id));
                let result = lease_result.and_then(|_| {
                    let request =
                        FileWriteRequest::from_approved_plan(&plan, approved_at, expires_at)?;
                    let gate = BrokerExecutionGate {
                        task_id: self.task_id.clone(),
                        cancelled_tasks: self.cancelled_tasks.clone(),
                    };
                    FileBroker::new(self.project_root.clone(), Storage::new(&self.state_root))
                        .write_with_gate(request, &gate)
                        .map(|result| {
                            json!({
                                "path": result.path,
                                "preSha256": result.pre_sha256,
                                "postSha256": result.post_sha256,
                                "created": result.created,
                            })
                        })
                });
                if let Ok(mut lease) = self.writer_lease.lock() {
                    lease.release_task(&self.task_id);
                }
                result
            }
            ToolCall::RunProjectCheck(arguments) => {
                let claimed = self
                    .check_tasks
                    .lock()
                    .map(|mut tasks| tasks.insert(self.task_id.clone()));
                match claimed {
                    Err(_) => Err(lock_error()),
                    Ok(false) => Err(AppError::new(
                        "tool_check_budget_exhausted",
                        "Only one project check may run per task.",
                    )),
                    Ok(true) => {
                        let cancellation = CheckCancellation::new();
                        let stop_watch = Arc::new(AtomicBool::new(false));
                        let stop_watch_thread = stop_watch.clone();
                        let cancelled_tasks = self.cancelled_tasks.clone();
                        let task_id = self.task_id.clone();
                        let cancellation_watch = cancellation.clone();
                        let watcher = thread::spawn(move || {
                            while !stop_watch_thread.load(Ordering::Acquire) {
                                if cancelled_tasks
                                    .lock()
                                    .map(|tasks| tasks.contains(&task_id))
                                    .unwrap_or(true)
                                {
                                    cancellation_watch.cancel();
                                    break;
                                }
                                thread::sleep(Duration::from_millis(20));
                            }
                        });
                        let result = crate::tool_broker::run_project_check(
                            &self.project_root,
                            arguments.check_id,
                            &cancellation,
                        );
                        stop_watch.store(true, Ordering::Release);
                        let _ = watcher.join();
                        result.and_then(|check| {
                            let exit_code = check.exit_code.unwrap_or(-1);
                            let duration_ms = check
                                .duration
                                .as_millis()
                                .min(u128::from(u64::MAX))
                                as u64;
                            receipt_outcome = ReceiptOutcome {
                                exit_code: check.exit_code,
                                duration_ms: Some(duration_ms),
                                timed_out: Some(
                                    check.termination
                                        == crate::tool_broker::CheckTermination::TimedOut,
                                ),
                                cancelled: Some(
                                    check.termination
                                        == crate::tool_broker::CheckTermination::Cancelled,
                                ),
                                truncated: Some(
                                    check.local_output_truncated
                                        || check.provider_output.truncated,
                                ),
                            };
                            self.emit(TaskEventKind::CommandResult {
                                command: format!(
                                    "run_project_check:{}",
                                    serde_json::to_string(&arguments.check_id)
                                        .unwrap_or_else(|_| "check".into())
                                ),
                                exit_code,
                                artifact_path: None,
                                artifact_sha256: None,
                                duration_ms: Some(duration_ms),
                                summary: Some(check.provider_output.text.clone()),
                                truncated: Some(check.provider_output.truncated),
                                source: Some(crate::model::CommandResultSource::Broker),
                            })?;
                            if check.termination == crate::tool_broker::CheckTermination::Cancelled
                            {
                                return Err(AppError::new(
                                    "task_cancelled",
                                    "The task was cancelled.",
                                ));
                            }
                            Ok(json!({
                                "checkId": arguments.check_id,
                                "exitCode": check.exit_code,
                                "durationMs": duration_ms,
                                "termination": format!("{:?}", check.termination).to_ascii_lowercase(),
                                "output": check.provider_output.text,
                                "truncated": check.provider_output.truncated,
                            }))
                        })
                    }
                }
            }
        };
        let duration_ms = started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
        if matches!(plan.call, ToolCall::RunProjectCheck(_)) {
            receipt_outcome.duration_ms.get_or_insert(duration_ms);
            receipt_outcome.timed_out.get_or_insert(false);
            receipt_outcome.cancelled.get_or_insert(false);
            receipt_outcome.truncated.get_or_insert(false);
        }
        let (status, result) = match outcome {
            Ok(data) => ("success", ProviderToolResult::success(data)),
            Err(error) => (
                "failed",
                ProviderToolResult::failed(error.code, error.message),
            ),
        };
        let (status, result) = if receipt_owned_by_file_write {
            (status, result)
        } else {
            let result_code = result.code.as_deref().unwrap_or("success");
            match self.persist_activity_receipt(
                &plan,
                execution_decision,
                execution_actor,
                result_code,
                &receipt_outcome,
            ) {
                Ok(()) => (status, result),
                Err(error) => (
                    "failed",
                    ProviderToolResult::failed(error.code, error.message),
                ),
            }
        };
        let result_summary = match &result.status {
            crate::runtime::ProviderToolStatus::Success => {
                Some("Tool completed successfully.".into())
            }
            crate::runtime::ProviderToolStatus::Denied => Some("Tool approval was denied.".into()),
            crate::runtime::ProviderToolStatus::Failed => result.message.clone(),
        };
        let _ = self.emit(TaskEventKind::ToolFinished {
            label: plan.tool_name.as_str().into(),
            status: status.into(),
            call_id: Some(plan.call_id.clone()),
            tool_name: Some(plan.tool_name.as_str().into()),
            summary: result_summary,
            diff_preview: preview,
            duration_ms: Some(duration_ms),
            truncated: preview_truncated,
        });
        result
    }
}

struct ApprovalDecisionResult {
    plan: ToolPlan,
    approved: bool,
    code: Option<String>,
}

impl ProviderToolBroker for BackendToolBroker {
    fn invoke(&self, invocation: ProviderToolInvocation) -> ProviderToolResult {
        if invocation.task_id != self.task_id || invocation.session_id != self.session_id {
            return ProviderToolResult::failed(
                "tool_context_invalid",
                "Tool invocation context is invalid.",
            );
        }
        if self.is_cancelled() {
            return ProviderToolResult::failed("task_cancelled", "The task was cancelled.");
        }
        if let Some(scope) = &self.packet_scope {
            if let Err(error) =
                crate::work_packet::ensure_packet_tool_scope(scope, &invocation.call)
            {
                return ProviderToolResult::failed(error.code, error.message);
            }
        }
        let mut plan = match ToolPlan::try_from(ToolPlanInput {
            task_id: self.task_id.clone(),
            session_id: self.session_id.clone(),
            project_id: self.project_id.clone(),
            runtime: self.runtime.clone(),
            call_id: invocation.call_id,
            call: invocation.call,
        }) {
            Ok(plan) => plan,
            Err(error) => return ProviderToolResult::failed(error.code, error.message),
        };
        if let ToolCall::ReadProjectText(arguments) = &plan.call {
            let read = FileBroker::new(self.project_root.clone(), Storage::new(&self.state_root))
                .read(&arguments.path, true);
            let preimage_sha256 = match read {
                Ok(read) => read.sha256,
                Err(error) => {
                    if let Err(receipt_error) =
                        self.persist_stopped_receipt(&plan, "rejected", error.code.as_str())
                    {
                        return ProviderToolResult::failed(
                            receipt_error.code,
                            receipt_error.message,
                        );
                    }
                    return ProviderToolResult::failed(error.code, error.message);
                }
            };
            if let Err(error) =
                plan.bind_approved_read(self.project_root.as_path(), preimage_sha256)
            {
                return ProviderToolResult::failed(error.code, error.message);
            }
        }
        let (preview, preview_truncated) = match self.plan_preview(&plan) {
            Ok(preview) => preview,
            Err(error) => return ProviderToolResult::failed(error.code, error.message),
        };
        if !plan.requires_approval() {
            return self.execute(
                plan,
                preview,
                preview_truncated,
                Utc::now(),
                Utc::now() + chrono::Duration::seconds(300),
            );
        }
        let pending = match self.approval_store.create(plan.clone(), Utc::now()) {
            Ok(pending) => pending,
            Err(error) => return ProviderToolResult::failed(error.code, error.message),
        };
        let action = format!("{} requires one-shot approval", plan.tool_name.as_str());
        if let Err(error) = self.emit(TaskEventKind::ApprovalRequested {
            action,
            risk: risk_label_for_tool(plan.tool_name).into(),
            approval_id: Some(pending.approval_id.clone()),
            call_id: Some(pending.call_id.clone()),
            tool_name: Some(plan.tool_name.as_str().into()),
            plan_digest: Some(pending.plan_digest.clone()),
            revision: Some(pending.revision),
            expires_at: Some(pending.expires_at.to_rfc3339()),
            target_paths: Some(pending.target_paths.clone()),
            preview: preview.clone(),
        }) {
            return ProviderToolResult::failed(error.code, error.message);
        }
        let decision = match self.wait_for_approval(&pending, &plan) {
            Ok(decision) => decision,
            Err(error) if error.code == "task_cancelled" => {
                return ProviderToolResult::failed(error.code, error.message)
            }
            Err(error) => return ProviderToolResult::failed(error.code, error.message),
        };
        if let Err(error) = self.emit(TaskEventKind::ApprovalResolved {
            approval_id: pending.approval_id.clone(),
            resolution: if decision.approved {
                ApprovalEventResolution::Approved
            } else {
                ApprovalEventResolution::Denied
            },
        }) {
            return ProviderToolResult::failed(error.code, error.message);
        }
        if !decision.approved {
            let code = decision.code.unwrap_or_else(|| "approval_denied".into());
            let (receipt_decision, receipt_actor) = if code == "approval_expired" {
                ("expired", "system")
            } else {
                ("denied", "user")
            };
            if let Err(error) = self.persist_activity_receipt(
                &decision.plan,
                receipt_decision,
                receipt_actor,
                &code,
                &ReceiptOutcome::default(),
            ) {
                return ProviderToolResult::failed(error.code, error.message);
            }
            let result = ProviderToolResult::denied(code, "Tool approval was denied.");
            let _ = self.emit(TaskEventKind::ToolFinished {
                label: plan.tool_name.as_str().into(),
                status: "denied".into(),
                call_id: Some(plan.call_id),
                tool_name: Some(plan.tool_name.as_str().into()),
                summary: Some("Tool approval was denied.".into()),
                diff_preview: preview,
                duration_ms: Some(0),
                truncated: preview_truncated,
            });
            return result;
        }
        self.execute(
            decision.plan,
            preview,
            preview_truncated,
            Utc::now(),
            pending.expires_at,
        )
    }
}

fn risk_label_for_tool(tool: crate::tool_broker::ToolName) -> &'static str {
    match tool {
        crate::tool_broker::ToolName::ReadProjectText => "projectRead",
        crate::tool_broker::ToolName::WriteProjectText => "projectWrite",
        crate::tool_broker::ToolName::RunProjectCheck => "process",
        crate::tool_broker::ToolName::ListProjectFiles => "readOnly",
    }
}

fn receipt_subject(plan: &ToolPlan) -> (Option<String>, Option<&'static str>) {
    match &plan.call {
        ToolCall::ListProjectFiles(arguments) => (
            arguments
                .prefix
                .as_deref()
                .and_then(|path| receipt_path(path, true)),
            None,
        ),
        ToolCall::ReadProjectText(arguments) => (receipt_path(&arguments.path, false), None),
        ToolCall::WriteProjectText(arguments) => (receipt_path(&arguments.path, false), None),
        ToolCall::RunProjectCheck(arguments) => (
            None,
            Some(match arguments.check_id {
                crate::tool_broker::CheckId::GitStatus => "git_status",
                crate::tool_broker::CheckId::CargoTestWorkspace => "cargo_test_workspace",
                crate::tool_broker::CheckId::PythonUnittest => "python_unittest",
            }),
        ),
    }
}

fn receipt_path(value: &str, allow_root: bool) -> Option<String> {
    canonical_project_relative_path(value, allow_root)
        .unwrap_or_else(|_| Some(RECEIPT_PATH_UNAVAILABLE.into()))
}

fn persist_cancelled_plan_receipts(state_root: &Path, plans: &[ToolPlan]) -> Result<(), AppError> {
    let receipts = plans
        .iter()
        .map(|plan| {
            let (path, check_id) = receipt_subject(plan);
            ToolReceipt::activity(
                &plan.task_id,
                &plan.session_id,
                &plan.call_id,
                &plan.plan_digest,
                plan.tool_name.as_str(),
                path.as_deref(),
                check_id,
                "cancelled",
                "system",
                Utc::now(),
                "task_cancelled",
                None,
                None,
                None,
                Some(true),
                None,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    if receipts.is_empty() {
        return Ok(());
    }
    Storage::new(state_root).prepare_receipts(&receipts)
}

fn tool_arguments_summary(plan: &ToolPlan) -> String {
    let summary = match &plan.call {
        ToolCall::WriteProjectText(arguments) => json!({
            "path": arguments.path,
            "expectedSha256": arguments.expected_sha256,
            "createOnly": arguments.create_only,
            "contentBytes": arguments.content.len(),
        }),
        _ => plan.normalized_arguments.clone(),
    };
    serde_json::to_string(&summary)
        .unwrap_or_else(|_| "{}".into())
        .chars()
        .take(4096)
        .collect()
}

pub struct GameStudioBackend {
    state_root: PathBuf,
    store: WorkspaceStore,
    core: Arc<Mutex<Core>>,
    handles: Arc<Mutex<HashMap<String, RuntimeHandle>>>,
    codex: CodexCliAdapter,
    sink: EventSink,
    mcp_cleanup: Result<mcp::McpCleanupRuntime, AppError>,
    catalog_root: Option<PathBuf>,
    approval_store: Arc<ApprovalStore>,
    writer_lease: Arc<Mutex<WriterLease>>,
    check_tasks: Arc<Mutex<HashSet<String>>>,
    cancelled_tasks: Arc<Mutex<HashSet<String>>>,
    packet_store: Arc<Mutex<crate::work_packet::PacketStore>>,
    task_packets: Arc<Mutex<HashMap<String, PacketBinding>>>,
    _owner: StorageOwner,
}

#[derive(Debug, Clone)]
struct PacketBinding {
    project_id: String,
    packet_id: String,
}

impl GameStudioBackend {
    #[cfg(debug_assertions)]
    #[doc(hidden)]
    pub fn set_codex_adapter_for_tests(&mut self, adapter: CodexCliAdapter) {
        self.codex = adapter;
    }

    pub fn create_work_packet(
        &self,
        request: CreateWorkPacketRequest,
    ) -> Result<crate::work_packet::WorkPacket, AppError> {
        if request.title.trim().is_empty()
            || request.title.len() > 200
            || request.prompt.trim().is_empty()
            || request.prompt.len() > 256 * 1024
        {
            return Err(AppError::new(
                "packet_invalid",
                "Work packet title or prompt is invalid.",
            ));
        }
        if !matches!(request.runtime.as_str(), "codex-cli" | "openai-compatible")
            || request.allowed_paths.is_empty()
            || request.allowed_paths.len() > 100
            || request.check_ids.is_empty()
            || request.check_ids.len() > 20
        {
            return Err(AppError::new(
                "packet_invalid",
                "Work packet scope or runtime is invalid.",
            ));
        }
        self.project_root(&request.project_id)?;
        let mut allowed_paths = Vec::with_capacity(request.allowed_paths.len());
        let mut seen_paths = std::collections::HashSet::new();
        for path in &request.allowed_paths {
            let normalized = crate::tool_broker::canonical_project_relative_path(path, false)
                .map_err(|_| {
                    AppError::new(
                        "packet_scope_invalid",
                        "Work packet path must be project-relative.",
                    )
                })?
                .ok_or_else(|| {
                    AppError::new(
                        "packet_scope_invalid",
                        "Work packet path must be project-relative.",
                    )
                })?;
            if !seen_paths.insert(normalized.clone()) {
                return Err(AppError::new(
                    "packet_scope_invalid",
                    "Work packet paths must be unique.",
                ));
            }
            allowed_paths.push(normalized);
        }
        let mut seen_checks = std::collections::HashSet::new();
        for check_id in &request.check_ids {
            if !matches!(
                check_id.as_str(),
                "git_status" | "cargo_test_workspace" | "python_unittest"
            ) || !seen_checks.insert(check_id)
            {
                return Err(AppError::new(
                    "packet_check_invalid",
                    "Work packet check IDs must be known and unique.",
                ));
            }
        }
        let packet = crate::work_packet::WorkPacket::new(
            uuid::Uuid::new_v4().to_string(),
            request.project_id,
            request.title,
            request.prompt,
            allowed_paths,
            request.check_ids,
            request.runtime,
        );
        self.packet_store
            .lock()
            .map_err(|_| lock_error())?
            .create(packet.clone())?;
        Ok(packet)
    }

    pub fn get_work_packet(
        &self,
        request: WorkPacketRequest,
    ) -> Result<crate::work_packet::WorkPacket, AppError> {
        self.project_root(&request.project_id)?;
        self.packet_store
            .lock()
            .map_err(|_| lock_error())?
            .load(&request.project_id, &request.packet_id)
    }
    pub fn list_work_packets(
        &self,
        request: ListWorkPacketsRequest,
    ) -> Result<Vec<crate::work_packet::WorkPacket>, AppError> {
        self.project_root(&request.project_id)?;
        self.packet_store
            .lock()
            .map_err(|_| lock_error())?
            .list(&request.project_id)
    }
    pub fn get_milestone_plan(
        &self,
        request: crate::milestones::PlanRequest,
    ) -> Result<crate::milestones::MilestonePlan, AppError> {
        let core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        if !self
            .store
            .snapshot()
            .projects
            .iter()
            .any(|p| p.id == request.project_id)
        {
            return Err(AppError::new(
                "project_missing",
                "Register a project before planning.",
            ));
        }
        core.storage.read_milestone_plan(&request.project_id)
    }

    pub fn save_milestone_plan(
        &self,
        request: crate::milestones::SavePlanRequest,
    ) -> Result<crate::milestones::MilestonePlan, AppError> {
        let core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        if !self
            .store
            .snapshot()
            .projects
            .iter()
            .any(|p| p.id == request.project_id)
        {
            return Err(AppError::new(
                "project_missing",
                "Register a project before planning.",
            ));
        }
        core.storage.save_milestone_plan(request)
    }

    pub fn open(root: impl AsRef<Path>, sink: EventSink) -> Result<Self, AppError> {
        Self::open_internal(root.as_ref(), None, sink)
    }

    pub fn open_with_catalog_root(
        state_root: impl AsRef<Path>,
        catalog_root: impl AsRef<Path>,
        sink: EventSink,
    ) -> Result<Self, AppError> {
        Self::open_internal(
            state_root.as_ref(),
            Some(catalog_root.as_ref().to_path_buf()),
            sink,
        )
    }

    fn open_internal(
        root: &Path,
        catalog_root: Option<PathBuf>,
        sink: EventSink,
    ) -> Result<Self, AppError> {
        let storage = Storage::new(root);
        let owner = storage.acquire_owner()?;
        let schedule_index = storage.read_schedule_index()?;
        let path = root.join("workspace.json");
        if !path.exists() {
            WorkspaceStore::open(&path)?.update(|_| Ok(()))?;
        }
        storage.migrate_v1_to_v2()?;
        let store = WorkspaceStore::open(&path)?;
        let index = match storage.read_session_index() {
            Ok(index) => index,
            Err(error) if error.code == "state_missing" => SessionIndex::default(),
            Err(error) => return Err(error),
        };
        storage.recover_pending_session_deletes(&index)?;
        // The index is a projection.  Include session directories that are not
        // listed (for example when a crash happened during index replacement)
        // and rebuild the index after event-log replay.
        let mut metadata_by_id: HashMap<String, SessionMetadata> = index
            .sessions
            .into_iter()
            .map(|metadata| (metadata.id.clone(), metadata))
            .collect();
        for id in storage.discover_session_ids()? {
            metadata_by_id.entry(id).or_insert_with(|| SessionMetadata {
                id: String::new(),
                created_at: String::new(),
                updated_at: String::new(),
                status: TaskStatus::Idle,
            });
        }
        let mut core = Core {
            storage,
            sessions: HashMap::new(),
            schedules: schedule_index.tasks,
        };
        for (id, mut metadata) in metadata_by_id {
            let snapshot = core.storage.read_session_snapshot(&id)?;
            if metadata.id.is_empty() {
                metadata = SessionMetadata {
                    id: id.clone(),
                    created_at: snapshot.created_at.clone(),
                    updated_at: snapshot.updated_at.clone(),
                    status: snapshot.status.clone(),
                };
            }
            let events = match core.storage.read_events(&metadata.id) {
                Ok(events) => events,
                // A missing log is an empty history (e.g. a newly-created
                // session); unreadable/corrupt logs remain hard failures.
                Err(error) if error.code == "state_missing" => Vec::new(),
                Err(error) => return Err(error),
            };
            let continuation_crash =
                is_persisted_continuation_without_start(&metadata, &snapshot, &events);
            let continuation_task_id = continuation_crash
                .then(|| snapshot.active_task_id.clone())
                .flatten();
            let sequence = validate_recovered_session(&metadata, &snapshot, &events)?;
            let results = core.storage.read_session_results(&metadata.id)?;
            let (mut snapshot, results) = replay_recovered_projection(snapshot, &events, results);
            if continuation_crash {
                snapshot.status = TaskStatus::Interrupted;
                snapshot.active_task_id = continuation_task_id;
                snapshot.updated_at = now();
            } else if matches!(
                snapshot.status,
                TaskStatus::Running
                    | TaskStatus::Queued
                    | TaskStatus::WaitingInput
                    | TaskStatus::WaitingApproval
            ) {
                snapshot.status = TaskStatus::Interrupted;
                snapshot.updated_at = now();
            }
            core.sessions.insert(
                id,
                SessionState {
                    snapshot,
                    sequence,
                    baseline: None,
                    results,
                    delta: String::new(),
                },
            );
        }
        validate_recovered_schedule_scopes(&core.schedules, &store.snapshot(), &core.sessions)?;
        // Validate every source before any recovery write; never truncate a partial index.
        for id in core.sessions.keys() {
            core.persist(id)?;
        }
        let packet_store = crate::work_packet::PacketStore::new(root.join("work-packets"))?;
        for project in &store.snapshot().projects {
            for packet in packet_store.list(&project.id)? {
                if matches!(
                    packet.status,
                    crate::work_packet::PacketStatus::Running
                        | crate::work_packet::PacketStatus::WaitingApproval
                        | crate::work_packet::PacketStatus::WaitingInput
                ) {
                    packet_store.append(
                        packet.revision,
                        crate::work_packet::PacketEvent::new(
                            &packet.id,
                            packet.last_sequence + 1,
                            crate::work_packet::PacketEventKind::Interrupted,
                        ),
                    )?;
                }
            }
        }
        Ok(Self {
            state_root: root.to_path_buf(),
            store,
            core: Arc::new(Mutex::new(core)),
            handles: Arc::new(Mutex::new(HashMap::new())),
            codex: CodexCliAdapter::default(),
            sink,
            mcp_cleanup: mcp::McpCleanupRuntime::new(4),
            catalog_root,
            approval_store: Arc::new(ApprovalStore::default()),
            writer_lease: Arc::new(Mutex::new(WriterLease::default())),
            check_tasks: Arc::new(Mutex::new(HashSet::new())),
            cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
            packet_store: Arc::new(Mutex::new(packet_store)),
            task_packets: Arc::new(Mutex::new(HashMap::new())),
            _owner: owner,
        })
    }
    pub fn load_workspace(&self) -> Result<WorkspaceSnapshot, AppError> {
        let core = self.core.lock().map_err(|_| lock_error())?;
        let value = core.storage.read_workspace()?;
        let settings = serde_json::from_value(value["settings"].clone())
            .map_err(|_| AppError::new("state_corrupt", "Invalid settings."))?;
        Ok(WorkspaceSnapshot {
            workspace: self.store.snapshot(),
            settings,
        })
    }
    pub fn save_provider(&mut self, input: ProviderInput) -> Result<ProviderPreset, AppError> {
        let core = self.core.clone();
        let guard = core.lock().map_err(|_| lock_error())?;
        guard.check()?;
        state::save_provider_record(&mut self.store, input)
    }
    pub fn add_idea(&mut self, input: IdeaInput) -> Result<IdeaBrief, AppError> {
        let core = self.core.clone();
        let guard = core.lock().map_err(|_| lock_error())?;
        guard.check()?;
        state::add_idea_record(&mut self.store, input)
    }
    pub fn register_project(
        &mut self,
        request: RegisterProjectRequest,
    ) -> Result<ProjectRecord, AppError> {
        let core = self.core.clone();
        let guard = core.lock().map_err(|_| lock_error())?;
        guard.check()?;
        project::register_project(&mut self.store, Path::new(request.path.trim()))
    }
    pub fn update_settings(
        &mut self,
        request: UpdateSettingsRequest,
    ) -> Result<Settings, AppError> {
        let settings = Settings {
            locale: request.locale,
            safety_mode: request.safety_mode,
            default_runtime: request.default_runtime,
        };
        let core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        core.storage.update_settings(&settings)
    }
    pub fn probe_provider(&self, r: ProviderProbeInput) -> Result<provider::ProbeResult, AppError> {
        provider::probe_provider(&provider::ProviderProbeRequest {
            base_url: r.base_url,
            model: r.model,
            credential: r.credential,
            generation_probe: r.generation_probe.unwrap_or(false),
        })
    }
    pub fn probe_mcp(&self, r: McpProbeInput) -> Result<provider::ProbeResult, AppError> {
        let cleanup = self.mcp_cleanup.as_ref().map_err(Clone::clone)?.handle();
        mcp::probe_mcp_with_cleanup(
            &mcp::McpProbeRequest {
                endpoint: r.endpoint,
                project_id: r.project_id,
            },
            &self.store.snapshot(),
            &cleanup,
        )
    }
    pub fn get_backend_health(&self) -> Result<BackendHealthSnapshot, AppError> {
        let observed_at = now();
        let (queue, storage) = {
            let core = self.core.lock().map_err(|_| lock_error())?;
            core.check()?;
            (core.queue_health(), Storage::new(&self.state_root))
        };
        let workspace = storage.read_workspace().and_then(|document| {
            let workspace = state::decode_workspace_document(&document)?;
            let settings: Settings = serde_json::from_value(document["settings"].clone())
                .map_err(|_| AppError::new("state_corrupt", "Invalid workspace settings."))?;
            Ok((workspace, settings))
        });

        let (storage, policy, provider_configured) = match workspace {
            Ok((workspace, settings)) => (
                StorageHealth {
                    status: HealthAvailability::Ready,
                    code: StorageHealthCode::StorageReady,
                    schema_version: Some(workspace.schema_version),
                    owner_lock: OwnerLockState::Held,
                },
                PolicyHealth {
                    status: HealthAvailability::Ready,
                    code: PolicyHealthCode::PolicyReady,
                    mode: Some(settings.safety_mode),
                },
                Some(!workspace.providers.is_empty()),
            ),
            Err(error) => (
                StorageHealth {
                    status: HealthAvailability::Limited,
                    code: map_storage_health_code(&error),
                    schema_version: None,
                    owner_lock: OwnerLockState::Held,
                },
                PolicyHealth {
                    status: HealthAvailability::Unavailable,
                    code: PolicyHealthCode::PolicyUnavailable,
                    mode: None,
                },
                None,
            ),
        };
        Ok(BackendHealthSnapshot {
            source: BackendHealthSource::Native,
            observed_at,
            storage,
            queue,
            policy,
            provider_configured,
            runtimes: runtime_inventory(&self.codex),
        })
    }
    pub fn list_runtimes(&self) -> Result<Vec<RuntimeInfo>, AppError> {
        self.core.lock().map_err(|_| lock_error())?.check()?;
        Ok(runtime_inventory(&self.codex))
    }
    pub fn list_skill_catalog(&self) -> Result<Vec<SkillCatalogEntry>, AppError> {
        let root = self
            .catalog_root
            .as_deref()
            .ok_or_else(catalog_unavailable)?;
        crate::skill_catalog::load_skill_catalog(root)
    }
    pub fn list_expert_roles(&self) -> Result<Vec<crate::expert_roles::ExpertRole>, AppError> {
        let root = self
            .catalog_root
            .as_deref()
            .ok_or_else(role_catalog_unavailable)?;
        crate::expert_roles::load_expert_roles(root)
    }

    pub fn list_scheduled_tasks(&self) -> Result<Vec<ScheduledTaskView>, AppError> {
        let core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        let mut tasks: Vec<_> = core.schedules.iter().map(ScheduledTaskView::from).collect();
        tasks.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(tasks)
    }

    pub fn create_scheduled_task(
        &self,
        request: CreateScheduledTaskRequest,
    ) -> Result<ScheduledTaskView, AppError> {
        validate_schedule_fields(
            &request.title,
            &request.prompt,
            &request.cadence,
            &request.runtime,
        )?;
        let workspace = self.store.snapshot();
        let timestamp = chrono::Utc::now();
        let next_run_at = if request.enabled {
            Some(
                request
                    .cadence
                    .next_after(timestamp)
                    .ok_or_else(schedule_invalid)?
                    .to_rfc3339(),
            )
        } else {
            None
        };
        let mut core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        validate_schedule_scope(&request.scope, &workspace, &core.sessions)?;
        if core.schedules.len() >= MAX_SCHEDULES {
            return Err(AppError::new(
                "schedule_bounds",
                "Scheduled task limit reached.",
            ));
        }
        let record = ScheduledTaskRecord {
            id: uuid::Uuid::new_v4().to_string(),
            title: request.title,
            prompt: request.prompt,
            cadence: request.cadence,
            enabled: request.enabled,
            scope: request.scope,
            runtime: request.runtime,
            status: if request.enabled {
                ScheduledTaskStatus::Active
            } else {
                ScheduledTaskStatus::Paused
            },
            revision: 1,
            next_run_at,
            last_run_at: None,
            created_at: timestamp.to_rfc3339(),
            updated_at: timestamp.to_rfc3339(),
        };
        let mut candidate = core.schedules.clone();
        candidate.push(record.clone());
        persist_schedules(&core.storage, &candidate)?;
        core.schedules = candidate;
        Ok(ScheduledTaskView::from(&record))
    }

    pub fn update_scheduled_task(
        &self,
        request: UpdateScheduledTaskRequest,
    ) -> Result<ScheduledTaskView, AppError> {
        if !crate::schedules::valid_identifier(&request.id)
            || request.expected_revision == 0
            || (request.title.is_none()
                && request.prompt.is_none()
                && request.cadence.is_none()
                && request.enabled.is_none()
                && request.scope.is_none()
                && request.runtime.is_none())
        {
            return Err(schedule_invalid());
        }
        let workspace = self.store.snapshot();
        let mut core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        let index = core
            .schedules
            .iter()
            .position(|record| record.id == request.id)
            .ok_or_else(schedule_not_found)?;
        let mut record = core.schedules[index].clone();
        if record.revision != request.expected_revision {
            return Err(AppError::new(
                "schedule_conflict",
                "Scheduled task changed since it was loaded.",
            ));
        }
        if matches!(
            record.status,
            ScheduledTaskStatus::Completed
                | ScheduledTaskStatus::Failed
                | ScheduledTaskStatus::Cancelled
        ) {
            return Err(schedule_terminal());
        }
        if let Some(title) = request.title {
            record.title = title;
        }
        if let Some(prompt) = request.prompt {
            record.prompt = prompt;
        }
        if let Some(cadence) = request.cadence {
            record.cadence = cadence;
        }
        if let Some(enabled) = request.enabled {
            record.enabled = enabled;
        }
        if let Some(scope) = request.scope {
            record.scope = scope;
        }
        if let Some(runtime) = request.runtime {
            record.runtime = runtime;
        }
        validate_schedule_fields(
            &record.title,
            &record.prompt,
            &record.cadence,
            &record.runtime,
        )?;
        validate_schedule_scope(&record.scope, &workspace, &core.sessions)?;
        let timestamp = chrono::Utc::now();
        let next_run_at = if record.enabled {
            Some(
                record
                    .cadence
                    .next_after(timestamp)
                    .ok_or_else(schedule_invalid)?
                    .to_rfc3339(),
            )
        } else {
            None
        };
        record.status = if record.enabled {
            ScheduledTaskStatus::Active
        } else {
            ScheduledTaskStatus::Paused
        };
        record.next_run_at = next_run_at;
        record.revision = record
            .revision
            .checked_add(1)
            .ok_or_else(schedule_invalid)?;
        record.updated_at = timestamp.to_rfc3339();
        let mut candidate = core.schedules.clone();
        candidate[index] = record.clone();
        persist_schedules(&core.storage, &candidate)?;
        core.schedules = candidate;
        Ok(ScheduledTaskView::from(&record))
    }

    pub fn cancel_scheduled_task(
        &self,
        request: CancelScheduledTaskRequest,
    ) -> Result<ScheduledTaskView, AppError> {
        if !crate::schedules::valid_identifier(&request.id) || request.expected_revision == 0 {
            return Err(schedule_invalid());
        }
        let mut core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        let index = core
            .schedules
            .iter()
            .position(|record| record.id == request.id)
            .ok_or_else(schedule_not_found)?;
        let mut record = core.schedules[index].clone();
        if record.revision != request.expected_revision {
            return Err(AppError::new(
                "schedule_conflict",
                "Scheduled task changed since it was loaded.",
            ));
        }
        if matches!(
            record.status,
            ScheduledTaskStatus::Completed
                | ScheduledTaskStatus::Failed
                | ScheduledTaskStatus::Cancelled
        ) {
            return Err(schedule_terminal());
        }
        record.status = ScheduledTaskStatus::Cancelled;
        record.enabled = false;
        record.next_run_at = None;
        record.revision = record
            .revision
            .checked_add(1)
            .ok_or_else(schedule_invalid)?;
        record.updated_at = now();
        let mut candidate = core.schedules.clone();
        candidate[index] = record.clone();
        persist_schedules(&core.storage, &candidate)?;
        core.schedules = candidate;
        Ok(ScheduledTaskView::from(&record))
    }
    fn project_root(&self, id: &str) -> Result<crate::policy::CanonicalProjectRoot, AppError> {
        let workspace = self.store.snapshot();
        let project = workspace
            .projects
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| AppError::new("project_not_found", "Project is not registered."))?;
        WorkspacePolicy::validate_root(Path::new(&project.canonical_path))
    }
    pub fn create_session(&mut self, r: CreateSessionRequest) -> Result<SessionView, AppError> {
        self.project_root(&r.project_id)?;
        if r.title.trim().is_empty()
            || r.title.len() > 200
            || r.title.chars().any(char::is_control)
            || !matches!(r.locale.as_str(), "en-US" | "vi-VN")
            || !matches!(r.runtime.as_str(), "codex-cli" | "openai-compatible")
        {
            return Err(AppError::new(
                "session_invalid",
                "Session configuration is invalid.",
            ));
        }
        let mut core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        if core.sessions.len() >= 100 {
            return Err(AppError::new("session_bounds", "Session limit reached."));
        }
        let snapshot = SessionSnapshot {
            schema_version: 2,
            id: uuid::Uuid::new_v4().to_string(),
            project_id: r.project_id,
            title: r.title,
            runtime: r.runtime,
            locale: r.locale,
            created_at: now(),
            updated_at: now(),
            status: TaskStatus::Idle,
            active_task_id: None,
            thread_id: None,
            revision: 1,
            pinned_at: None,
            unread: false,
            archived_at: None,
            forked_from_session_id: None,
            pending_fork_thread_id: None,
            messages: Vec::new(),
        };
        let view = SessionView::from(&snapshot);
        core.sessions.insert(
            snapshot.id.clone(),
            SessionState {
                snapshot,
                sequence: 0,
                baseline: None,
                results: Vec::new(),
                delta: String::new(),
            },
        );
        core.persist(&view.id)?;
        Ok(view)
    }
    pub fn list_sessions(&self) -> Result<Vec<SessionView>, AppError> {
        let core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        let mut sessions: Vec<_> = core
            .sessions
            .values()
            .map(|s| SessionView::from(&s.snapshot))
            .collect();
        sessions.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(sessions)
    }
    pub fn update_session(
        &mut self,
        request: UpdateSessionRequest,
    ) -> Result<SessionView, AppError> {
        let mut core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        let original = core
            .sessions
            .get(&request.session_id)
            .ok_or_else(missing_session)?
            .clone();
        if original.snapshot.revision != request.expected_revision {
            return Err(AppError::new(
                "session_conflict",
                "Session changed since it was loaded.",
            ));
        }

        let mut candidate = original.clone();
        let changed = match request.mutation {
            SessionMutation::Rename { title } => {
                let title = title.trim();
                if title.is_empty() || title.len() > 200 || title.chars().any(char::is_control) {
                    return Err(AppError::new(
                        "session_invalid",
                        "Session configuration is invalid.",
                    ));
                }
                if candidate.snapshot.title == title {
                    false
                } else {
                    candidate.snapshot.title = title.to_owned();
                    true
                }
            }
            SessionMutation::SetPinned { pinned } => {
                if candidate.snapshot.pinned_at.is_some() == pinned {
                    false
                } else {
                    candidate.snapshot.pinned_at = pinned.then(now);
                    true
                }
            }
            SessionMutation::SetUnread { unread } => {
                if candidate.snapshot.unread == unread {
                    false
                } else {
                    candidate.snapshot.unread = unread;
                    true
                }
            }
            SessionMutation::SetArchived { archived } => {
                if archived
                    && candidate.snapshot.status != TaskStatus::Idle
                    && !candidate.snapshot.status.is_terminal()
                {
                    return Err(AppError::new(
                        "session_active",
                        "An active session cannot be archived.",
                    ));
                }
                if candidate.snapshot.archived_at.is_some() == archived {
                    false
                } else {
                    candidate.snapshot.archived_at = archived.then(now);
                    true
                }
            }
        };
        if !changed {
            return Ok(SessionView::from(&original.snapshot));
        }
        candidate.snapshot.revision = candidate
            .snapshot
            .revision
            .checked_add(1)
            .ok_or_else(|| AppError::new("session_revision", "Session revision is invalid."))?;
        let view = SessionView::from(&candidate.snapshot);
        core.sessions.insert(request.session_id.clone(), candidate);
        if let Err(error) = core.persist(&request.session_id) {
            core.sessions.insert(request.session_id, original);
            return Err(error);
        }
        Ok(view)
    }
    pub fn fork_session(&mut self, request: ForkSessionRequest) -> Result<SessionView, AppError> {
        let mut core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        let source = core
            .sessions
            .get(&request.source_session_id)
            .ok_or_else(missing_session)?
            .clone();
        if source.snapshot.revision != request.expected_revision {
            return Err(AppError::new(
                "session_conflict",
                "Session changed since it was loaded.",
            ));
        }
        if core.sessions.len() >= 100 {
            return Err(AppError::new("session_bounds", "Session limit reached."));
        }
        let pending_fork_thread_id = if source.snapshot.runtime == "codex-cli" {
            Some(source.snapshot.thread_id.clone().ok_or_else(|| {
                AppError::new(
                    "fork_unavailable",
                    "No confirmed Codex thread is available to fork.",
                )
            })?)
        } else {
            None
        };
        let suffix = " (fork)";
        let mut title = source.snapshot.title.clone();
        while title.len().saturating_add(suffix.len()) > 200 {
            title.pop();
        }
        title.push_str(suffix);
        let created_at = now();
        let snapshot = SessionSnapshot {
            schema_version: 2,
            id: uuid::Uuid::new_v4().to_string(),
            project_id: source.snapshot.project_id.clone(),
            title,
            runtime: source.snapshot.runtime.clone(),
            locale: source.snapshot.locale.clone(),
            created_at: created_at.clone(),
            updated_at: created_at,
            status: TaskStatus::Idle,
            active_task_id: None,
            thread_id: None,
            revision: 1,
            pinned_at: None,
            unread: false,
            archived_at: None,
            forked_from_session_id: Some(source.snapshot.id.clone()),
            pending_fork_thread_id,
            messages: source.snapshot.messages.clone(),
        };
        let view = SessionView::from(&snapshot);
        core.sessions.insert(
            snapshot.id.clone(),
            SessionState {
                snapshot,
                sequence: 0,
                baseline: None,
                results: Vec::new(),
                delta: String::new(),
            },
        );
        if let Err(error) = core.persist(&view.id) {
            core.sessions.remove(&view.id);
            return Err(error);
        }
        Ok(view)
    }
    pub fn delete_session(&mut self, request: DeleteSessionRequest) -> Result<(), AppError> {
        let mut core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        let session = core
            .sessions
            .get(&request.session_id)
            .ok_or_else(missing_session)?;
        if session.snapshot.revision != request.expected_revision {
            return Err(AppError::new(
                "session_conflict",
                "Session changed since it was loaded.",
            ));
        }
        if session.snapshot.status != TaskStatus::Idle && !session.snapshot.status.is_terminal() {
            return Err(AppError::new(
                "session_active",
                "An active session cannot be deleted.",
            ));
        }
        if session.snapshot.archived_at.is_none() {
            return Err(AppError::new(
                "session_not_archived",
                "Archive the session before deleting it permanently.",
            ));
        }
        if core.schedules.iter().any(|schedule| {
            matches!(
                &schedule.scope,
                ScheduleScope::Session { session_id } if session_id == &request.session_id
            )
        }) {
            return Err(AppError::new(
                "session_referenced",
                "A scheduled task still references this session.",
            ));
        }
        let index = SessionIndex {
            schema_version: 2,
            sessions: core
                .sessions
                .values()
                .filter(|candidate| candidate.snapshot.id != request.session_id)
                .map(|candidate| SessionMetadata {
                    id: candidate.snapshot.id.clone(),
                    created_at: candidate.snapshot.created_at.clone(),
                    updated_at: candidate.snapshot.updated_at.clone(),
                    status: candidate.snapshot.status.clone(),
                })
                .collect(),
        };
        core.storage
            .delete_session_bundle(&request.session_id, &index)?;
        core.sessions.remove(&request.session_id);
        Ok(())
    }
    pub fn start_task(&mut self, r: StartTaskRequest) -> Result<TaskStarted, AppError> {
        self.start_turn(r, false, None)
    }
    pub fn send_session_turn(&mut self, r: StartTaskRequest) -> Result<TaskStarted, AppError> {
        self.start_turn(r, true, None)
    }
    pub fn start_work_packet(
        &mut self,
        r: StartWorkPacketRequest,
    ) -> Result<TaskStarted, AppError> {
        self.start_work_packet_with_states(
            r,
            &[
                crate::work_packet::PacketStatus::Draft,
                crate::work_packet::PacketStatus::Ready,
            ],
        )
    }
    pub fn retry_work_packet(
        &mut self,
        r: StartWorkPacketRequest,
    ) -> Result<TaskStarted, AppError> {
        self.start_work_packet_with_states(
            r,
            &[
                crate::work_packet::PacketStatus::Failed,
                crate::work_packet::PacketStatus::Interrupted,
                crate::work_packet::PacketStatus::Blocked,
                crate::work_packet::PacketStatus::Completed,
            ],
        )
    }
    pub fn verify_work_packet(
        &mut self,
        r: VerifyWorkPacketRequest,
    ) -> Result<crate::work_packet::WorkPacket, AppError> {
        let mut packet = self.get_work_packet(WorkPacketRequest {
            project_id: r.project_id.clone(),
            packet_id: r.packet_id.clone(),
        })?;
        if packet.revision != r.expected_revision {
            return Err(AppError::new(
                "packet_revision",
                "Work packet revision is stale.",
            ));
        }
        if packet.status != crate::work_packet::PacketStatus::Completed {
            return Err(AppError::new(
                "packet_state",
                "Only a completed packet can run acceptance checks.",
            ));
        }
        let attempt_id = packet
            .attempt_id
            .clone()
            .ok_or_else(|| AppError::new("packet_attempt", "Packet has no completed attempt."))?;
        let session = {
            let core = self.core.lock().map_err(|_| lock_error())?;
            core.check()?;
            core.sessions
                .get(&r.session_id)
                .ok_or_else(missing_session)?
                .clone()
        };
        if session.snapshot.project_id != packet.project_id
            || session.snapshot.runtime != packet.runtime
            || session.snapshot.active_task_id.as_deref() != Some(attempt_id.as_str())
            || session.snapshot.status != TaskStatus::Completed
        {
            return Err(AppError::new(
                "packet_binding",
                "Work packet and completed session bindings do not match.",
            ));
        }
        let root = self.project_root(&packet.project_id)?;
        if packet.scope_enforcement
            == crate::work_packet::PacketScopeEnforcement::ProjectRootSandbox
        {
            packet = self.validate_completed_packet_scope(&packet, &session, &root)?;
            if packet.status == crate::work_packet::PacketStatus::Blocked {
                return Ok(packet);
            }
        }

        let verification_key = format!("verify:{}:{}", packet.id, attempt_id);
        {
            let mut checks = self.check_tasks.lock().map_err(|_| lock_error())?;
            if !checks.insert(verification_key.clone()) {
                return Err(AppError::new(
                    "packet_check_active",
                    "Packet acceptance checks are already running.",
                ));
            }
        }
        let result = (|| {
            for check_name in packet.check_ids.clone() {
                let check_id = check_id_from_name(&check_name)?;
                let before_digest = crate::work_packet::packet_project_digest(&root, &packet)?;
                let observed = crate::tool_broker::run_project_check(
                    &root,
                    check_id,
                    &CheckCancellation::new(),
                )?;
                let mut exit_code = observed.exit_code.unwrap_or(-1);
                let duration_ms = observed.duration.as_millis().min(u128::from(u64::MAX)) as u64;
                let after_digest = crate::work_packet::packet_project_digest(&root, &packet)?;
                let mut summary = observed.provider_output.text;
                if before_digest != after_digest {
                    exit_code = -1;
                    summary = "Acceptance input changed while the check was running.".into();
                } else if observed.termination != crate::tool_broker::CheckTermination::Completed {
                    exit_code = -1;
                    summary = format!("Acceptance check ended as {:?}.", observed.termination);
                } else if summary.trim().is_empty() {
                    summary = "Backend-owned acceptance check completed.".into();
                }
                {
                    let mut core = self.core.lock().map_err(|_| lock_error())?;
                    let current = core
                        .sessions
                        .get_mut(&r.session_id)
                        .ok_or_else(missing_session)?;
                    if current.snapshot.active_task_id.as_deref() != Some(attempt_id.as_str())
                        || current.snapshot.status != TaskStatus::Completed
                    {
                        return Err(AppError::new(
                            "packet_binding",
                            "Completed session changed before verification.",
                        ));
                    }
                    if current.results.len() >= 1000 {
                        return Err(AppError::new(
                            "result_bounds",
                            "Results exceed safety limits.",
                        ));
                    }
                    current.results.push(ResultRecord::new(
                        format!("run_project_check:{check_name}"),
                        exit_code,
                        duration_ms,
                        summary,
                        None,
                    ));
                    core.persist(&r.session_id)?;
                }
                if packet.scope_enforcement
                    == crate::work_packet::PacketScopeEnforcement::ProjectRootSandbox
                {
                    packet = self.validate_completed_packet_scope(&packet, &session, &root)?;
                    if packet.status == crate::work_packet::PacketStatus::Blocked {
                        return Ok(packet);
                    }
                }
                let evidence = if exit_code == 0 {
                    crate::work_packet::CheckEvidence::success(
                        &packet.id,
                        &attempt_id,
                        &check_name,
                        &after_digest,
                    )
                } else {
                    crate::work_packet::CheckEvidence::failure(
                        &packet.id,
                        &attempt_id,
                        &check_name,
                        &after_digest,
                        exit_code,
                    )
                };
                packet = self.packet_store.lock().map_err(|_| lock_error())?.append(
                    packet.revision,
                    crate::work_packet::PacketEvent::new(
                        &packet.id,
                        packet.last_sequence + 1,
                        crate::work_packet::PacketEventKind::CheckObserved(evidence),
                    ),
                )?;
                if packet.status == crate::work_packet::PacketStatus::Failed {
                    break;
                }
            }
            Ok(packet)
        })();
        if let Ok(mut checks) = self.check_tasks.lock() {
            checks.remove(&verification_key);
        }
        result
    }

    fn validate_completed_packet_scope(
        &self,
        packet: &crate::work_packet::WorkPacket,
        session: &SessionState,
        root: &CanonicalProjectRoot,
    ) -> Result<crate::work_packet::WorkPacket, AppError> {
        let kind = match session
            .baseline
            .as_ref()
            .map(|baseline| ChangeCollector::collect(root, baseline))
        {
            Some(Ok(changes)) => {
                let paths = crate::work_packet::packet_scope_violations(packet, &changes);
                if paths.is_empty() {
                    return Ok(packet.clone());
                }
                crate::work_packet::PacketEventKind::ScopeViolated { paths }
            }
            Some(Err(_)) | None => crate::work_packet::PacketEventKind::ScopeValidationFailed,
        };
        self.packet_store.lock().map_err(|_| lock_error())?.append(
            packet.revision,
            crate::work_packet::PacketEvent::new(&packet.id, packet.last_sequence + 1, kind),
        )
    }
    fn start_work_packet_with_states(
        &mut self,
        r: StartWorkPacketRequest,
        allowed_states: &[crate::work_packet::PacketStatus],
    ) -> Result<TaskStarted, AppError> {
        let packet = self.get_work_packet(WorkPacketRequest {
            project_id: r.project_id.clone(),
            packet_id: r.packet_id.clone(),
        })?;
        let session = self
            .list_sessions()?
            .into_iter()
            .find(|session| session.id == r.session_id)
            .ok_or_else(missing_session)?;
        crate::work_packet::validate_packet_start(
            &packet,
            r.expected_revision,
            &session.project_id,
            &session.runtime,
            allowed_states,
        )?;
        self.start_turn(
            StartTaskRequest {
                session_id: r.session_id,
                prompt: packet.prompt,
                model: r.model,
                provider_id: r.provider_id,
                credential: r.credential,
                skill_ids: r.skill_ids,
            },
            false,
            Some(PacketBinding {
                project_id: r.project_id,
                packet_id: r.packet_id,
            }),
        )
    }

    pub fn respond_tool_approval(
        &self,
        request: RespondToolApprovalRequest,
    ) -> Result<(), AppError> {
        let choice = match request.choice.as_str() {
            "approve" => ApprovalChoice::Approve,
            "deny" => ApprovalChoice::Deny,
            _ => {
                return Err(AppError::new(
                    "approval_choice_invalid",
                    "Approval choice is invalid.",
                ))
            }
        };
        if request.approval_id.is_empty()
            || request.task_id.is_empty()
            || request.session_id.is_empty()
            || request.project_id.is_empty()
            || request.plan_digest.is_empty()
            || request.revision == 0
        {
            return Err(AppError::new(
                "approval_request_invalid",
                "Approval request is invalid.",
            ));
        }
        self.approval_store.respond(
            crate::tool_broker::ApprovalDecision {
                approval_id: request.approval_id,
                task_id: request.task_id,
                session_id: request.session_id,
                project_id: request.project_id,
                plan_digest: request.plan_digest,
                revision: request.revision,
                choice,
            },
            Utc::now(),
        )
    }
    fn start_turn(
        &mut self,
        r: StartTaskRequest,
        continuation: bool,
        packet_binding: Option<PacketBinding>,
    ) -> Result<TaskStarted, AppError> {
        if r.prompt.trim().is_empty() || r.prompt.len() > 256 * 1024 || r.prompt.contains('\0') {
            return Err(AppError::new(
                "task_invalid",
                "Prompt exceeds safety limits.",
            ));
        }
        let original = {
            let core = self.core.lock().map_err(|_| lock_error())?;
            core.check()?;
            core.sessions
                .get(&r.session_id)
                .ok_or_else(missing_session)?
                .clone()
        };
        if original.snapshot.archived_at.is_some() {
            return Err(AppError::new(
                "session_archived",
                "Unarchive the session before starting another turn.",
            ));
        }
        if !original.snapshot.status.is_terminal() && original.snapshot.status != TaskStatus::Idle {
            return Err(AppError::new(
                "task_active",
                "Session already has an active task.",
            ));
        }
        if original.snapshot.messages.len() > 98 {
            return Err(AppError::new(
                "message_bounds",
                "Session message limit reached.",
            ));
        }
        if continuation
            && original.snapshot.runtime == "codex-cli"
            && original.snapshot.thread_id.is_none()
            && original.snapshot.pending_fork_thread_id.is_none()
        {
            return Err(AppError::new(
                "resume_unavailable",
                "No confirmed Codex thread is available.",
            ));
        }
        if !continuation && original.snapshot.active_task_id.is_some() {
            return Err(AppError::new(
                "session_has_task",
                "Use the session turn command to continue.",
            ));
        }
        let root = self.project_root(&original.snapshot.project_id)?;
        let selected_context = match r.skill_ids.as_deref() {
            Some(ids) if !ids.is_empty() => {
                let catalog_root = self
                    .catalog_root
                    .as_deref()
                    .ok_or_else(catalog_unavailable)?;
                crate::skill_catalog::load_selected_skill_context(catalog_root, ids)?
            }
            _ => String::new(),
        };
        let task_id = uuid::Uuid::new_v4().to_string();
        let packet_scope = match packet_binding.as_ref() {
            Some(binding) => {
                let packet = self.get_work_packet(WorkPacketRequest {
                    project_id: binding.project_id.clone(),
                    packet_id: binding.packet_id.clone(),
                })?;
                Some(crate::work_packet::WorkPacketScope::from_packet(&packet)?)
            }
            None => None,
        };
        let mut messages = original.snapshot.messages.clone();
        messages.push(ProviderChatMessage::user(&r.prompt));
        let provider_request = if original.snapshot.runtime == "openai-compatible" {
            let workspace = self.store.snapshot();
            let preset = workspace
                .providers
                .iter()
                .find(|p| Some(&p.id) == r.provider_id.as_ref())
                .ok_or_else(|| {
                    AppError::new("provider_not_found", "Provider is not configured.")
                })?;
            let mut runtime_messages = messages.clone();
            if !selected_context.is_empty() {
                runtime_messages.insert(
                    0,
                    ProviderChatMessage {
                        role: "system".into(),
                        content: selected_context.clone(),
                    },
                );
            }
            let request = ProviderChatRequest {
                task_id: task_id.clone(),
                session_id: r.session_id.clone(),
                endpoint: preset.base_url.clone(),
                model: r.model.clone().unwrap_or_else(|| preset.model.clone()),
                credential: r.credential,
                messages: runtime_messages,
                timeout_ms: 30_000,
            };
            ProviderChatAdapter::new().validate(&request)?;
            Some(request)
        } else {
            None
        };
        let codex_request = if original.snapshot.runtime == "codex-cli" {
            let request = RuntimeRequest {
                task_id: task_id.clone(),
                session_id: r.session_id.clone(),
                project_root: root.to_path_buf(),
                prompt: crate::skill_catalog::compose_runtime_prompt(&r.prompt, &selected_context)?,
                model: r.model.clone(),
                resume_thread_id: if continuation
                    && original.snapshot.pending_fork_thread_id.is_none()
                {
                    original.snapshot.thread_id.clone()
                } else {
                    None
                },
                fork_thread_id: original.snapshot.pending_fork_thread_id.clone(),
                environment: Default::default(),
            };
            self.codex.validate(&request)?;
            Some(request)
        } else {
            None
        };
        if let Some(binding) = packet_binding.clone() {
            let packet_store = self.packet_store.lock().map_err(|_| lock_error())?;
            let packet = packet_store.load(&binding.project_id, &binding.packet_id)?;
            let event = crate::work_packet::PacketEvent::new(
                &binding.packet_id,
                packet.last_sequence + 1,
                crate::work_packet::PacketEventKind::AttemptStarted {
                    attempt_id: task_id.clone(),
                },
            );
            packet_store.append(packet.revision, event)?;
            self.task_packets
                .lock()
                .map_err(|_| lock_error())?
                .insert(task_id.clone(), binding);
        }
        {
            let mut core = self.core.lock().map_err(|_| lock_error())?;
            let session = core
                .sessions
                .get_mut(&r.session_id)
                .ok_or_else(missing_session)?;
            if session.baseline.is_none() && original.snapshot.active_task_id.is_none() {
                session.baseline = Some(ChangeCollector::capture_baseline(&root)?);
            }
            session.sequence = 0;
            session.delta.clear();
            session.snapshot.status = TaskStatus::Queued;
            session.snapshot.active_task_id = Some(task_id.clone());
            session.snapshot.messages = messages;
            if let Err(error) = core.persist(&r.session_id) {
                core.sessions.insert(r.session_id.clone(), original.clone());
                return Err(error);
            }
        }
        let core_events = self.core.clone();
        let runtime_handles = self.handles.clone();
        let packet_store = self.packet_store.clone();
        let task_packets = self.task_packets.clone();
        let approval_store = self.approval_store.clone();
        let cancelled_tasks = self.cancelled_tasks.clone();
        let packet_root = root.clone();
        let startup_failure = Arc::new(Mutex::new(None::<AppError>));
        let startup_failure_sink = startup_failure.clone();
        let external = self.sink.clone();
        let route_event: BrokerEventSink = Arc::new(move |mut event| {
            let event_task_id = event.task_id.clone();
            let event_session_id = event.session_id.clone();
            if let TaskEventKind::CommandResult {
                artifact_path: Some(path),
                artifact_sha256,
                source: Some(crate::model::CommandResultSource::Broker),
                ..
            } = &mut event.kind
            {
                *artifact_sha256 = Some(crate::work_packet::recorded_artifact_sha256(
                    &packet_root,
                    path,
                )?);
            }
            let terminal_kind = event.kind.clone();
            let mut failure_event = None;
            let accepted = match core_events.lock() {
                Ok(mut core) => {
                    if let Some(session) = core.sessions.get(&event.session_id) {
                        let expected = session.sequence.saturating_add(1);
                        if event.sequence != expected {
                            event.sequence = expected;
                        }
                    }
                    match core.accept(&event) {
                        Ok(accepted) => accepted,
                        Err(error) => {
                            if let Ok(mut failure) = startup_failure_sink.lock() {
                                if failure.is_none() {
                                    *failure = Some(error.clone());
                                }
                            }
                            failure_event = Some(core.quarantine_task(&event));
                            false
                        }
                    }
                }
                Err(_) => false,
            };
            let handle = failure_event.as_ref().and_then(|_| {
                runtime_handles
                    .lock()
                    .ok()
                    .and_then(|mut handles| handles.remove(&event.task_id))
            });
            if let Some(handle) = handle {
                let _ = handle.cancel();
            }
            if accepted {
                let packet_state_event = match &terminal_kind {
                    TaskEventKind::ApprovalRequested { .. } => {
                        Some(crate::work_packet::PacketEventKind::WaitingApproval)
                    }
                    TaskEventKind::ApprovalResolved { resolution, .. } => Some(
                        if matches!(resolution, crate::model::ApprovalEventResolution::Denied) {
                            crate::work_packet::PacketEventKind::ApprovalDenied
                        } else {
                            crate::work_packet::PacketEventKind::Resumed
                        },
                    ),
                    TaskEventKind::UserInputRequested { .. } => {
                        Some(crate::work_packet::PacketEventKind::WaitingInput)
                    }
                    _ => None,
                };
                if let Some(kind) = packet_state_event {
                    let binding = task_packets
                        .lock()
                        .ok()
                        .and_then(|bindings| bindings.get(&event_task_id).cloned());
                    if let Some(binding) = binding {
                        if let Ok(store) = packet_store.lock() {
                            if let Ok(packet) = store.load(&binding.project_id, &binding.packet_id)
                            {
                                let _ = store.append(
                                    packet.revision,
                                    crate::work_packet::PacketEvent::new(
                                        &binding.packet_id,
                                        packet.last_sequence + 1,
                                        kind,
                                    ),
                                );
                            }
                        }
                    }
                }
                if let TaskEventKind::CommandResult {
                    command, exit_code, ..
                } = &terminal_kind
                {
                    if command.starts_with("run_project_check:") {
                        let binding = task_packets
                            .lock()
                            .ok()
                            .and_then(|bindings| bindings.get(&event_task_id).cloned());
                        if let Some(binding) = binding {
                            if let Ok(store) = packet_store.lock() {
                                if let Ok(packet) =
                                    store.load(&binding.project_id, &binding.packet_id)
                                {
                                    if packet.attempt_id.as_deref() == Some(event_task_id.as_str())
                                    {
                                        if let Ok(project_digest) =
                                            crate::work_packet::packet_project_digest(
                                                &packet_root,
                                                &packet,
                                            )
                                        {
                                            if let Ok(Some(evidence)) = crate::work_packet::check_evidence_from_broker_command(
                                                &packet,
                                                &event_task_id,
                                                command,
                                                *exit_code,
                                                &project_digest,
                                            ) {
                                                let _ = store.append(
                                                    packet.revision,
                                                    crate::work_packet::PacketEvent::new(
                                                        &binding.packet_id,
                                                        packet.last_sequence + 1,
                                                        crate::work_packet::PacketEventKind::CheckObserved(
                                                            evidence,
                                                        ),
                                                    ),
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                match &terminal_kind {
                    kind if kind.is_cancellation() => {
                        if let Ok(mut cancelled) = cancelled_tasks.lock() {
                            cancelled.insert(event_task_id.clone());
                        }
                        approval_store.cancel(&event_task_id);
                        if let Ok(mut bindings) = task_packets.lock() {
                            if let Some(binding) = bindings.remove(&event_task_id) {
                                if let Ok(store) = packet_store.lock() {
                                    if let Ok(packet) =
                                        store.load(&binding.project_id, &binding.packet_id)
                                    {
                                        let _ = store.append(
                                            packet.revision,
                                            crate::work_packet::PacketEvent::new(
                                                &binding.packet_id,
                                                packet.last_sequence + 1,
                                                crate::work_packet::PacketEventKind::Cancelled,
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }
                    TaskEventKind::TaskCompleted | TaskEventKind::TaskFailed { .. } => {
                        approval_store.terminate(&event_task_id);
                        if let Ok(mut bindings) = task_packets.lock() {
                            if let Some(binding) = bindings.remove(&event_task_id) {
                                if let Ok(store) = packet_store.lock() {
                                    if let Ok(packet) =
                                        store.load(&binding.project_id, &binding.packet_id)
                                    {
                                        let success =
                                            matches!(&terminal_kind, TaskEventKind::TaskCompleted);
                                        let scope_event = if success
                                            && packet.scope_enforcement
                                                == crate::work_packet::PacketScopeEnforcement::ProjectRootSandbox
                                        {
                                            let baseline = core_events.lock().ok().and_then(|core| {
                                                core.sessions
                                                    .get(&event_session_id)
                                                    .and_then(|session| session.baseline.clone())
                                            });
                                            match baseline.map(|baseline| {
                                                ChangeCollector::collect(&packet_root, &baseline)
                                            }) {
                                                Some(Ok(changes)) => {
                                                    let paths = crate::work_packet::packet_scope_violations(
                                                        &packet,
                                                        &changes,
                                                    );
                                                    (!paths.is_empty()).then_some(
                                                        crate::work_packet::PacketEventKind::ScopeViolated {
                                                            paths,
                                                        },
                                                    )
                                                }
                                                Some(Err(_)) | None => Some(
                                                    crate::work_packet::PacketEventKind::ScopeValidationFailed,
                                                ),
                                            }
                                        } else {
                                            None
                                        };
                                        let input_digest = success
                                            .then(|| {
                                                crate::work_packet::packet_project_digest(
                                                    &packet_root,
                                                    &packet,
                                                )
                                                .ok()
                                            })
                                            .flatten();
                                        if let Some(kind) = scope_event.or_else(|| {
                                            packet_terminal_event(&terminal_kind, input_digest)
                                        }) {
                                            let _ = store.append(
                                                packet.revision,
                                                crate::work_packet::PacketEvent::new(
                                                    &binding.packet_id,
                                                    packet.last_sequence + 1,
                                                    kind,
                                                ),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
                let is_terminal = matches!(
                    terminal_kind,
                    kind if kind.is_terminal()
                );
                if is_terminal {
                    if let Ok(mut handles) = runtime_handles.lock() {
                        handles.remove(&event_task_id);
                    }
                }
                external(event);
            } else if let Some(failure) = failure_event {
                external(failure);
            }
            if accepted {
                Ok(())
            } else {
                Err(AppError::new(
                    "task_event_stale",
                    "Task event was no longer accepted.",
                ))
            }
        });
        let sink_route = route_event.clone();
        let sink: EventSink = Arc::new(move |event| {
            let _ = sink_route(event);
        });
        let broker = Arc::new(BackendToolBroker {
            state_root: self.state_root.clone(),
            project_root: root.clone(),
            project_id: original.snapshot.project_id.clone(),
            task_id: task_id.clone(),
            session_id: r.session_id.clone(),
            runtime: original.snapshot.runtime.clone(),
            packet_scope,
            approval_store: self.approval_store.clone(),
            writer_lease: self.writer_lease.clone(),
            check_tasks: self.check_tasks.clone(),
            cancelled_tasks: self.cancelled_tasks.clone(),
            emit: route_event.clone(),
        });
        let started = if let Some(request) = provider_request {
            ProviderChatAdapter::with_broker(broker).start(request, sink)
        } else {
            let core_thread = self.core.clone();
            let session_id = r.session_id.clone();
            let expected_task = task_id.clone();
            self.codex
                .clone()
                .with_thread_sink(Arc::new(move |id| {
                    let mut core = core_thread.lock().map_err(|_| lock_error())?;
                    core.check()?;
                    let original = core
                        .sessions
                        .get(&session_id)
                        .ok_or_else(missing_session)?
                        .clone();
                    if original.snapshot.active_task_id.as_deref() != Some(&expected_task)
                        || original.snapshot.status.is_terminal()
                    {
                        return Ok(());
                    }
                    let mut candidate = original.clone();
                    candidate.snapshot.thread_id = Some(id);
                    candidate.snapshot.pending_fork_thread_id = None;
                    core.sessions.insert(session_id.clone(), candidate);
                    if let Err(error) = core.persist(&session_id) {
                        core.sessions.insert(session_id.clone(), original);
                        return Err(error);
                    }
                    Ok(())
                }))
                .start(codex_request.expect("Codex request was validated"), sink)
        };
        match started {
            Ok(handle) => {
                let startup_error = startup_failure.lock().map_err(|_| lock_error())?.take();
                if let Some(error) = startup_error {
                    let _ = handle.cancel();
                    let mut core = self.core.lock().map_err(|_| lock_error())?;
                    core.sessions.insert(r.session_id.clone(), original);
                    core.persist(&r.session_id)?;
                    return Err(error);
                }
                let mut handle = Some(handle);
                let should_store = {
                    let core = self.core.lock().map_err(|_| lock_error())?;
                    let session = core
                        .sessions
                        .get(&r.session_id)
                        .ok_or_else(missing_session)?;
                    session.snapshot.active_task_id.as_deref() == Some(task_id.as_str())
                        && !session.snapshot.status.is_terminal()
                };
                let previous_handle = {
                    let mut handles = self.handles.lock().map_err(|_| lock_error())?;
                    let previous = original
                        .snapshot
                        .active_task_id
                        .as_ref()
                        .and_then(|previous| handles.remove(previous));
                    if should_store {
                        handles.insert(
                            task_id.clone(),
                            handle.take().expect("runtime handle is available"),
                        );
                    }
                    previous
                };
                if should_store {
                    // A terminal event may have arrived between the status check
                    // and insertion. Recheck after insertion; later terminal
                    // events remove the handle through the normal event route.
                    let still_active = {
                        let core = self.core.lock().map_err(|_| lock_error())?;
                        core.sessions.get(&r.session_id).is_some_and(|session| {
                            session.snapshot.active_task_id.as_deref() == Some(task_id.as_str())
                                && !session.snapshot.status.is_terminal()
                        })
                    };
                    if !still_active {
                        handle = self
                            .handles
                            .lock()
                            .map_err(|_| lock_error())?
                            .remove(&task_id);
                    }
                }
                drop(previous_handle);
                drop(handle);
                Ok(TaskStarted {
                    task_id,
                    session_id: r.session_id,
                })
            }
            Err(error) => {
                let mut core = self.core.lock().map_err(|_| lock_error())?;
                core.sessions.insert(r.session_id.clone(), original);
                core.persist(&r.session_id)?;
                Err(error)
            }
        }
    }
    pub fn cancel_task(&self, r: CancelTaskRequest) -> Result<(), AppError> {
        let handle = self
            .handles
            .lock()
            .map_err(|_| lock_error())?
            .remove(&r.task_id);
        let Some(handle) = handle else {
            // Terminal handles are removed as soon as their terminal event is
            // durably accepted. Preserve the historical idempotent cancel
            // behavior for a task that is already terminal.
            let core = self.core.lock().map_err(|_| lock_error())?;
            if core.sessions.values().any(|session| {
                session.snapshot.active_task_id.as_deref() == Some(r.task_id.as_str())
                    && session.snapshot.status.is_terminal()
            }) {
                return Ok(());
            }
            return Err(AppError::new("task_not_found", "Task is not active."));
        };
        if let Ok(mut cancelled) = self.cancelled_tasks.lock() {
            cancelled.insert(r.task_id.clone());
        }
        let cancelled_plans = self.approval_store.cancel_with_plans(&r.task_id);
        let cancel_result = handle.cancel();
        // The approval store wakes the provider worker, which may emit its
        // terminal cancellation synchronously. Finish that event before
        // writing cancellation receipts so both in-process writers do not
        // race on the workspace lock and quarantine the task.
        let receipt_result = persist_cancelled_plan_receipts(&self.state_root, &cancelled_plans);
        receipt_result?;
        cancel_result
    }
    pub fn list_project_files(&self, r: ProjectFilesRequest) -> Result<Vec<FileEntry>, AppError> {
        WorkspaceFiles::list(
            &self.project_root(&r.project_id)?,
            ListFilesRequest {
                include_ignored: false,
            },
        )
    }
    pub fn read_project_file(&self, r: ReadProjectFileRequest) -> Result<TextPreview, AppError> {
        WorkspaceFiles::read_text(&self.project_root(&r.project_id)?, Path::new(&r.path))
    }
    pub fn get_session_changes(&self, r: SessionRequest) -> Result<Vec<ChangeRecord>, AppError> {
        let core = self.core.lock().map_err(|_| lock_error())?;
        let s = core
            .sessions
            .get(&r.session_id)
            .ok_or_else(missing_session)?;
        let baseline = s.baseline.as_ref().ok_or_else(|| {
            AppError::new(
                "baseline_unavailable",
                "No verified session baseline is available.",
            )
        })?;
        ChangeCollector::collect(&self.project_root(&s.snapshot.project_id)?, baseline)
    }
    pub fn get_session_results(&self, r: SessionRequest) -> Result<Vec<ResultRecord>, AppError> {
        let core = self.core.lock().map_err(|_| lock_error())?;
        core.check()?;
        if !core.sessions.contains_key(&r.session_id) {
            return Err(missing_session());
        }
        core.storage.read_session_results(&r.session_id)
    }
    pub fn read_packet_artifact(
        &self,
        r: ReadPacketArtifactRequest,
    ) -> Result<TextPreview, AppError> {
        let packet = self.get_work_packet(WorkPacketRequest {
            project_id: r.project_id.clone(),
            packet_id: r.packet_id,
        })?;
        if packet.attempt_id.is_none() {
            return Err(AppError::new(
                "artifact_not_recorded",
                "The packet has no attempt-bound artifact.",
            ));
        }
        let core = self.core.lock().map_err(|_| lock_error())?;
        let session = core
            .sessions
            .get(&r.session_id)
            .ok_or_else(missing_session)?;
        if session.snapshot.project_id != r.project_id
            || session.snapshot.active_task_id != packet.attempt_id
        {
            return Err(AppError::new(
                "artifact_binding",
                "The artifact session is not bound to this packet attempt.",
            ));
        }
        let results = core.storage.read_session_results(&r.session_id)?;
        let recorded = results
            .iter()
            .find(|result| result.artifact_path.as_deref() == Some(r.artifact_path.as_str()))
            .ok_or_else(|| {
                AppError::new(
                    "artifact_not_recorded",
                    "The artifact was not recorded by this packet attempt.",
                )
            })?;
        let expected_digest = recorded.artifact_sha256.as_deref().ok_or_else(|| {
            AppError::new(
                "artifact_unverified",
                "The recorded artifact has no immutable identity.",
            )
        })?;
        let root = self.project_root(&r.project_id)?;
        let observed_digest =
            crate::work_packet::recorded_artifact_sha256(&root, &r.artifact_path)?;
        if observed_digest != expected_digest {
            return Err(AppError::new(
                "artifact_stale",
                "The recorded artifact changed after it was produced.",
            ));
        }
        WorkspaceFiles::read_text(&root, Path::new(&r.artifact_path))
    }
}
fn runtime_inventory(codex: &CodexCliAdapter) -> Vec<RuntimeInfo> {
    let codex_probe = codex.probe();
    vec![
        RuntimeInfo {
            id: "codex-cli".into(),
            status: codex_probe.status.into(),
            code: codex_probe.code.into(),
            tools_available: true,
        },
        RuntimeInfo {
            id: "openai-compatible".into(),
            status: "unverified".into(),
            code: "provider_not_probed".into(),
            tools_available: true,
        },
        RuntimeInfo {
            id: "hermes".into(),
            status: "unavailable".into(),
            code: "runtime_unavailable".into(),
            tools_available: false,
        },
    ]
}

fn check_id_from_name(value: &str) -> Result<crate::tool_broker::CheckId, AppError> {
    match value {
        "git_status" => Ok(crate::tool_broker::CheckId::GitStatus),
        "cargo_test_workspace" => Ok(crate::tool_broker::CheckId::CargoTestWorkspace),
        "python_unittest" => Ok(crate::tool_broker::CheckId::PythonUnittest),
        _ => Err(AppError::new(
            "packet_check_invalid",
            "Work packet check ID is not supported.",
        )),
    }
}

fn unavailable_queue_health() -> QueueHealth {
    QueueHealth {
        state: QueueState::Unavailable,
        active_task_count: None,
        queued_count: None,
        running_count: None,
        waiting_input_count: None,
        waiting_approval_count: None,
        interrupted_count: None,
    }
}

fn map_storage_health_code(error: &AppError) -> StorageHealthCode {
    match error.code.as_str() {
        "state_missing" => StorageHealthCode::StorageMissing,
        "state_unreadable" | "state_permission" => StorageHealthCode::StorageUnreadable,
        "state_corrupt" | "state_invalid" => StorageHealthCode::StorageCorrupt,
        "state_version" => StorageHealthCode::StorageVersion,
        _ => StorageHealthCode::StorageLimited,
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
fn missing_session() -> AppError {
    AppError::new("session_not_found", "Session does not exist.")
}
fn lock_error() -> AppError {
    AppError::new("state_lock", "Workspace state is temporarily unavailable.")
}

fn catalog_unavailable() -> AppError {
    AppError::new(
        "skill_catalog_unavailable",
        "Canonical skill catalog is unavailable.",
    )
}

fn role_catalog_unavailable() -> AppError {
    AppError::new(
        "role_catalog_unavailable",
        "Canonical expert role catalog is unavailable.",
    )
}

fn schedule_invalid() -> AppError {
    crate::schedules::schedule_error(
        "schedule_invalid",
        "Scheduled task configuration is invalid.",
    )
}

fn schedule_not_found() -> AppError {
    crate::schedules::schedule_error("schedule_not_found", "Scheduled task does not exist.")
}

fn schedule_terminal() -> AppError {
    crate::schedules::schedule_error(
        "schedule_terminal",
        "Scheduled task is terminal and cannot be changed.",
    )
}

fn validate_schedule_fields(
    title: &str,
    prompt: &str,
    cadence: &ScheduleCadence,
    runtime: &str,
) -> Result<(), AppError> {
    if !crate::schedules::valid_title(title)
        || !crate::schedules::valid_prompt(prompt)
        || !cadence.validate()
        || !crate::schedules::valid_runtime(runtime)
    {
        return Err(schedule_invalid());
    }
    Ok(())
}

fn validate_schedule_scope(
    scope: &ScheduleScope,
    workspace: &Workspace,
    sessions: &HashMap<String, SessionState>,
) -> Result<(), AppError> {
    let valid = match scope {
        ScheduleScope::Workspace => true,
        ScheduleScope::Project { project_id } => {
            crate::schedules::valid_identifier(project_id)
                && workspace
                    .projects
                    .iter()
                    .any(|project| project.id == *project_id)
        }
        ScheduleScope::Session { session_id } => {
            crate::schedules::valid_identifier(session_id)
                && sessions.get(session_id).is_some_and(|session| {
                    workspace
                        .projects
                        .iter()
                        .any(|project| project.id == session.snapshot.project_id)
                })
        }
    };
    if valid {
        Ok(())
    } else {
        Err(crate::schedules::schedule_error(
            "schedule_scope_invalid",
            "Scheduled task scope does not exist.",
        ))
    }
}

fn validate_recovered_schedule_scopes(
    schedules: &[ScheduledTaskRecord],
    workspace: &Workspace,
    sessions: &HashMap<String, SessionState>,
) -> Result<(), AppError> {
    for schedule in schedules {
        if validate_schedule_scope(&schedule.scope, workspace, sessions).is_err() {
            return Err(AppError::new(
                "state_corrupt",
                "Scheduled task scope is invalid and was left unchanged.",
            ));
        }
    }
    Ok(())
}

fn persist_schedules(storage: &Storage, schedules: &[ScheduledTaskRecord]) -> Result<(), AppError> {
    storage.write_schedule_index(&ScheduledTaskIndex {
        schema_version: crate::schedules::SCHEDULE_SCHEMA_VERSION,
        tasks: schedules.to_vec(),
    })
}

fn validate_recovered_session(
    metadata: &SessionMetadata,
    snapshot: &SessionSnapshot,
    events: &[TaskEvent],
) -> Result<u64, AppError> {
    if metadata.id != snapshot.id || metadata.created_at != snapshot.created_at {
        return Err(AppError::new(
            "state_corrupt",
            "Session index does not match its snapshot.",
        ));
    }
    if events.is_empty() {
        if !matches!(
            snapshot.status,
            TaskStatus::Idle | TaskStatus::Queued | TaskStatus::Interrupted
        ) {
            return Err(AppError::new(
                "state_corrupt",
                "Session event history is inconsistent.",
            ));
        }
        return Ok(0);
    }

    let mut task_id: Option<&str> = None;
    let mut sequence = 0;
    let mut status = TaskStatus::Queued;
    for event in events {
        if event.session_id != snapshot.id
            || event.runtime != snapshot.runtime
            || event.timestamp.is_empty()
        {
            return Err(AppError::new(
                "state_corrupt",
                "Session event history is inconsistent.",
            ));
        }
        if task_id != Some(event.task_id.as_str()) {
            if task_id.is_some() && !status.is_terminal()
                || event.sequence != 1
                || !matches!(event.kind, TaskEventKind::TaskStarted)
            {
                return Err(AppError::new(
                    "state_corrupt",
                    "Session event sequence is invalid.",
                ));
            }
            task_id = Some(&event.task_id);
            sequence = 0;
            status = TaskStatus::Queued;
        }
        if status.is_terminal() || event.sequence != sequence + 1 {
            return Err(AppError::new(
                "state_corrupt",
                "Session event sequence is invalid.",
            ));
        }
        sequence = event.sequence;
        let next_status = match &event.kind {
            TaskEventKind::TaskStarted => Some(TaskStatus::Running),
            TaskEventKind::ApprovalRequested { .. } => Some(TaskStatus::WaitingApproval),
            TaskEventKind::ApprovalResolved { .. } => Some(TaskStatus::Running),
            TaskEventKind::UserInputRequested { .. } => Some(TaskStatus::WaitingInput),
            TaskEventKind::TaskCompleted => Some(TaskStatus::Completed),
            TaskEventKind::TaskFailed { code, .. } if code == "task_cancelled" => {
                Some(TaskStatus::Cancelled)
            }
            TaskEventKind::TaskFailed { .. } => Some(TaskStatus::Failed),
            TaskEventKind::TaskCancelled => Some(TaskStatus::Cancelled),
            _ => None,
        };
        if let Some(next) = next_status {
            if !crate::task::can_transition(status.clone(), next.clone()) {
                return Err(AppError::new(
                    "state_corrupt",
                    "Session event state transition is invalid.",
                ));
            }
            status = next;
        } else if status != TaskStatus::Running {
            return Err(AppError::new(
                "state_corrupt",
                "Session event is invalid while the task is waiting.",
            ));
        }
    }
    // The event stream is the durable commit record. Snapshot/index status
    // and timestamps are projections and may lag. The sole identity exception
    // is the durable queued continuation snapshot written immediately before
    // its new TaskStarted event; all other identity drift remains corruption.
    if snapshot.active_task_id.as_deref() != task_id
        && !is_persisted_continuation_without_start(metadata, snapshot, events)
    {
        return Err(AppError::new(
            "state_corrupt",
            "Session snapshot identity does not match its event history.",
        ));
    }
    Ok(sequence)
}

fn is_persisted_continuation_without_start(
    metadata: &SessionMetadata,
    snapshot: &SessionSnapshot,
    events: &[TaskEvent],
) -> bool {
    let Some(last) = events.last() else {
        return false;
    };
    matches!(
        snapshot.status,
        TaskStatus::Queued | TaskStatus::Interrupted
    ) && metadata.status == snapshot.status
        && snapshot.active_task_id.as_deref() != Some(last.task_id.as_str())
        && snapshot
            .active_task_id
            .as_deref()
            .is_some_and(|id| !id.is_empty())
        && matches!(
            last.kind,
            TaskEventKind::TaskCompleted
                | TaskEventKind::TaskFailed { .. }
                | TaskEventKind::TaskCancelled
        )
        && snapshot
            .messages
            .last()
            .is_some_and(|message| message.role == "user")
}

fn replay_recovered_projection(
    mut snapshot: SessionSnapshot,
    events: &[TaskEvent],
    mut results: Vec<ResultRecord>,
) -> (SessionSnapshot, Vec<ResultRecord>) {
    let mut delta = String::new();
    let mut generated_messages: Vec<ProviderChatMessage> = Vec::new();
    let mut generated_results: Vec<ResultRecord> = Vec::new();
    for event in events {
        snapshot.updated_at = event.timestamp.clone();
        match &event.kind {
            TaskEventKind::TaskStarted => {
                snapshot.status = TaskStatus::Running;
                snapshot.active_task_id = Some(event.task_id.clone());
            }
            TaskEventKind::AssistantDelta { text } => delta.push_str(text),
            TaskEventKind::AssistantMessage { text } => delta = text.clone(),
            TaskEventKind::CommandResult {
                command,
                exit_code,
                artifact_path,
                artifact_sha256,
                duration_ms,
                summary,
                source,
                ..
            } => {
                let (duration_ms, summary, artifact_path, artifact_sha256) =
                    if *source == Some(crate::model::CommandResultSource::Broker) {
                        (
                            duration_ms.unwrap_or(0),
                            summary
                                .clone()
                                .unwrap_or_else(|| "Broker-observed command result.".into()),
                            artifact_path.clone(),
                            artifact_sha256.clone(),
                        )
                    } else {
                        (
                            0,
                            "Runtime-reported command; regression evidence unverified.".into(),
                            None,
                            None,
                        )
                    };
                generated_results.push(
                    ResultRecord::new(command, *exit_code, duration_ms, summary, artifact_path)
                        .with_artifact_sha256(artifact_sha256),
                );
            }
            TaskEventKind::ApprovalRequested { .. } => {
                snapshot.status = TaskStatus::WaitingApproval
            }
            TaskEventKind::ApprovalResolved { .. } => snapshot.status = TaskStatus::Running,
            TaskEventKind::UserInputRequested { .. } => snapshot.status = TaskStatus::WaitingInput,
            TaskEventKind::TaskCompleted => snapshot.status = TaskStatus::Completed,
            TaskEventKind::TaskFailed { code, .. } if code == "task_cancelled" => {
                snapshot.status = TaskStatus::Cancelled
            }
            TaskEventKind::TaskFailed { .. } => snapshot.status = TaskStatus::Failed,
            TaskEventKind::TaskCancelled => snapshot.status = TaskStatus::Cancelled,
            _ => {}
        }
        if snapshot.status.is_terminal() && !delta.is_empty() {
            generated_messages.push(ProviderChatMessage {
                role: "assistant".into(),
                content: std::mem::take(&mut delta),
            });
        }
    }
    if !delta.is_empty() {
        generated_messages.push(ProviderChatMessage {
            role: "assistant".into(),
            content: delta,
        });
    }

    // Existing projections may already contain a durable prefix.  Append only
    // the missing suffix, preserving user messages and avoiding duplicate
    // assistant messages/results across repeated recovery.
    let existing_assistants = snapshot
        .messages
        .iter()
        .filter(|message| message.role == "assistant")
        .count();
    snapshot
        .messages
        .extend(generated_messages.into_iter().skip(existing_assistants));
    let existing_results = results.len();
    results.extend(generated_results.into_iter().skip(existing_results));
    (snapshot, results)
}

fn packet_terminal_event(
    kind: &TaskEventKind,
    input_digest: Option<String>,
) -> Option<crate::work_packet::PacketEventKind> {
    if kind.is_cancellation() {
        return Some(crate::work_packet::PacketEventKind::Cancelled);
    }
    match kind {
        TaskEventKind::TaskCompleted => Some(crate::work_packet::PacketEventKind::AttemptEnded {
            success: true,
            input_digest,
        }),
        TaskEventKind::TaskFailed { .. } => {
            Some(crate::work_packet::PacketEventKind::AttemptEnded {
                success: false,
                input_digest: None,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;

    fn running_core(data: &tempfile::TempDir) -> Core {
        let snapshot = SessionSnapshot {
            schema_version: 2,
            id: "session".into(),
            project_id: "project".into(),
            title: "Cancellation".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
            created_at: "now".into(),
            updated_at: "now".into(),
            status: TaskStatus::Running,
            active_task_id: Some("task".into()),
            thread_id: None,
            revision: 1,
            pinned_at: None,
            unread: false,
            archived_at: None,
            forked_from_session_id: None,
            pending_fork_thread_id: None,
            messages: vec![],
        };
        let storage = Storage::new(data.path());
        storage.write_session_snapshot(&snapshot).unwrap();
        storage.write_session_results(&snapshot.id, &[]).unwrap();
        storage
            .append_event(&TaskEvent::new(
                "task",
                "session",
                1,
                "now",
                "codex-cli",
                TaskEventKind::TaskStarted,
            ))
            .unwrap();
        Core {
            storage,
            sessions: HashMap::from([(
                snapshot.id.clone(),
                SessionState {
                    snapshot,
                    sequence: 1,
                    baseline: None,
                    results: vec![],
                    delta: String::new(),
                },
            )]),
            schedules: vec![],
        }
    }

    #[test]
    fn cancellation_failure_updates_core_and_recovery_projection_to_cancelled() {
        let data = tempfile::tempdir().unwrap();
        let mut core = running_core(&data);
        let event = TaskEvent::new(
            "task",
            "session",
            2,
            "later",
            "codex-cli",
            TaskEventKind::TaskFailed {
                code: "task_cancelled".into(),
                message: "The task was cancelled.".into(),
            },
        );

        assert!(core.accept(&event).unwrap());
        assert_eq!(
            core.sessions["session"].snapshot.status,
            TaskStatus::Cancelled
        );

        let events = core.storage.read_events("session").unwrap();
        let metadata = SessionMetadata {
            id: "session".into(),
            created_at: "now".into(),
            updated_at: "later".into(),
            status: TaskStatus::Cancelled,
        };
        let snapshot = core.sessions["session"].snapshot.clone();
        assert_eq!(
            validate_recovered_session(&metadata, &snapshot, &events).unwrap(),
            2
        );
        let (replayed, _) = replay_recovered_projection(snapshot, &events, vec![]);
        assert_eq!(replayed.status, TaskStatus::Cancelled);
    }

    #[test]
    fn cancellation_failure_maps_to_cancelled_packet_terminal_event() {
        let kind = TaskEventKind::TaskFailed {
            code: "task_cancelled".into(),
            message: "The task was cancelled.".into(),
        };
        assert_eq!(
            packet_terminal_event(&kind, None),
            Some(crate::work_packet::PacketEventKind::Cancelled)
        );
        assert_eq!(
            packet_terminal_event(
                &TaskEventKind::TaskFailed {
                    code: "provider_timeout".into(),
                    message: "timed out".into(),
                },
                None,
            ),
            Some(crate::work_packet::PacketEventKind::AttemptEnded {
                success: false,
                input_digest: None,
            })
        );
    }
}

#[cfg(test)]
mod health_tests {
    use super::*;

    #[test]
    fn queue_health_counts_active_statuses_without_interrupted() {
        let data = tempfile::tempdir().unwrap();
        let session = |id: &str, status: TaskStatus| SessionState {
            snapshot: SessionSnapshot {
                schema_version: 2,
                id: id.into(),
                project_id: "project".into(),
                title: "Health count".into(),
                runtime: "codex-cli".into(),
                locale: "en-US".into(),
                created_at: "2026-09-09T00:00:00Z".into(),
                updated_at: "2026-09-09T00:00:00Z".into(),
                status,
                active_task_id: None,
                thread_id: None,
                revision: 1,
                pinned_at: None,
                unread: false,
                archived_at: None,
                forked_from_session_id: None,
                pending_fork_thread_id: None,
                messages: vec![],
            },
            sequence: 0,
            baseline: None,
            results: vec![],
            delta: String::new(),
        };
        let core = Core {
            storage: Storage::new(data.path()),
            sessions: std::collections::HashMap::from([
                ("queued".into(), session("queued", TaskStatus::Queued)),
                ("running".into(), session("running", TaskStatus::Running)),
                (
                    "waiting-input".into(),
                    session("waiting-input", TaskStatus::WaitingInput),
                ),
                (
                    "waiting-approval".into(),
                    session("waiting-approval", TaskStatus::WaitingApproval),
                ),
                (
                    "interrupted".into(),
                    session("interrupted", TaskStatus::Interrupted),
                ),
            ]),
            schedules: vec![],
        };

        let queue = core.queue_health();

        assert_eq!(queue.state, QueueState::Active);
        assert_eq!(queue.active_task_count, Some(4));
        assert_eq!(queue.queued_count, Some(1));
        assert_eq!(queue.running_count, Some(1));
        assert_eq!(queue.waiting_input_count, Some(1));
        assert_eq!(queue.waiting_approval_count, Some(1));
        assert_eq!(queue.interrupted_count, Some(1));
    }

    #[test]
    fn storage_health_code_mapping_is_allowlisted_and_safe() {
        let cases = [
            ("state_missing", StorageHealthCode::StorageMissing),
            ("state_unreadable", StorageHealthCode::StorageUnreadable),
            ("state_permission", StorageHealthCode::StorageUnreadable),
            ("state_corrupt", StorageHealthCode::StorageCorrupt),
            ("state_invalid", StorageHealthCode::StorageCorrupt),
            ("state_version", StorageHealthCode::StorageVersion),
            ("untrusted_code", StorageHealthCode::StorageLimited),
        ];

        for (code, expected) in cases {
            assert_eq!(
                map_storage_health_code(&AppError::new(code, "private error message")),
                expected,
                "unexpected mapping for {code}"
            );
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn broker_receipts(root: &Path, session_id: &str) -> Vec<serde_json::Value> {
        let journal = root
            .join("sessions")
            .join(session_id)
            .join("tool-receipts.jsonl");
        std::fs::read_to_string(journal)
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn catalog_fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("registry")).unwrap();
        std::fs::create_dir_all(root.path().join("skills/demo-skill")).unwrap();
        std::fs::write(
            root.path().join("registry/capabilities.yaml"),
            "capabilities:\n  - id: demo-skill\n    path: skills/demo-skill/SKILL.md\n    risk_level: read-only\n    maturity: beta\n",
        )
        .unwrap();
        std::fs::write(
            root.path().join("skills/demo-skill/SKILL.md"),
            "---\nname: demo-skill\ndescription: Use when testing selected runtime context.\nmetadata:\n  studio:\n    risk_level: read-only\n    maturity: beta\n---\n# Secret backend-only body\n",
        )
        .unwrap();
        root
    }

    #[test]
    fn selected_skills_are_validated_for_runtime_without_persisting_their_bodies() {
        let data = tempfile::tempdir().unwrap();
        let catalog = catalog_fixture();
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join("Assets")).unwrap();
        std::fs::create_dir(project.path().join("ProjectSettings")).unwrap();
        std::fs::write(
            project.path().join("ProjectSettings/ProjectVersion.txt"),
            "m_EditorVersion: 6000.3.10f1",
        )
        .unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(project.path())
            .status()
            .unwrap()
            .success());
        let mut backend = GameStudioBackend::open_with_catalog_root(
            data.path(),
            catalog.path(),
            Arc::new(|_| {}),
        )
        .unwrap();
        backend.codex = CodexCliAdapter::sync_started_for_tests();
        let registered = backend
            .register_project(RegisterProjectRequest {
                path: project.path().display().to_string(),
            })
            .unwrap();
        let session = backend
            .create_session(CreateSessionRequest {
                project_id: registered.id,
                title: "Skills".into(),
                runtime: "codex-cli".into(),
                locale: "en-US".into(),
            })
            .unwrap();

        let invalid = backend
            .start_task(StartTaskRequest {
                session_id: session.id.clone(),
                prompt: "Another request".into(),
                model: None,
                provider_id: None,
                credential: None,
                skill_ids: Some(vec!["missing-skill".into()]),
            })
            .unwrap_err();
        assert_eq!(invalid.code, "skill_selection_invalid");

        backend
            .start_task(StartTaskRequest {
                session_id: session.id.clone(),
                prompt: "Original user request".into(),
                model: None,
                provider_id: None,
                credential: None,
                skill_ids: Some(vec!["demo-skill".into()]),
            })
            .unwrap();
        let persisted = backend.list_sessions().unwrap().pop().unwrap();
        assert_eq!(persisted.messages.len(), 1);
        assert_eq!(persisted.messages[0].content, "Original user request");
        assert!(!persisted.messages[0].content.contains("backend-only body"));
    }

    #[test]
    fn provider_broker_waits_for_one_shot_approval_before_reading() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("src")).unwrap();
        std::fs::write(
            project.path().join("src/main.ts"),
            "export const value = 1;\n",
        )
        .unwrap();
        let project_root = WorkspacePolicy::validate_root(project.path()).unwrap();
        let approval_store = Arc::new(ApprovalStore::default());
        let events = Arc::new(Mutex::new(Vec::<TaskEvent>::new()));
        let event_sink: BrokerEventSink = {
            let events = events.clone();
            Arc::new(move |event| {
                events.lock().unwrap().push(event);
                Ok(())
            })
        };
        let broker = Arc::new(BackendToolBroker {
            state_root: data.path().to_path_buf(),
            project_root,
            project_id: "project".into(),
            task_id: "task".into(),
            session_id: "session".into(),
            runtime: "openai-compatible".into(),
            packet_scope: None,
            approval_store: approval_store.clone(),
            writer_lease: Arc::new(Mutex::new(WriterLease::default())),
            check_tasks: Arc::new(Mutex::new(HashSet::new())),
            cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
            emit: event_sink,
        });
        let call = ToolCall::ReadProjectText(crate::tool_broker::ReadProjectTextArgs {
            path: "src/main.ts".into(),
        });
        let plan = ToolPlan::try_from(ToolPlanInput {
            task_id: "task".into(),
            session_id: "session".into(),
            project_id: "project".into(),
            runtime: "openai-compatible".into(),
            call_id: "call-1".into(),
            call: call.clone(),
        })
        .unwrap();
        let unbound_digest = plan.plan_digest.clone();
        let approval_store_for_thread = approval_store.clone();
        let broker_for_thread = broker.clone();
        let worker = std::thread::spawn(move || {
            broker_for_thread.invoke(ProviderToolInvocation {
                task_id: "task".into(),
                session_id: "session".into(),
                call_id: "call-1".into(),
                call,
            })
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let pending = events
                .lock()
                .unwrap()
                .iter()
                .find_map(|event| match &event.kind {
                    TaskEventKind::ApprovalRequested {
                        approval_id: Some(approval_id),
                        revision: Some(revision),
                        plan_digest: Some(plan_digest),
                        ..
                    } => Some((approval_id.clone(), *revision, plan_digest.clone())),
                    _ => None,
                });
            if let Some((approval_id, revision, plan_digest)) = pending {
                assert_ne!(plan_digest, unbound_digest);
                approval_store_for_thread
                    .respond(
                        crate::tool_broker::ApprovalDecision {
                            approval_id,
                            task_id: "task".into(),
                            session_id: "session".into(),
                            project_id: "project".into(),
                            plan_digest,
                            revision,
                            choice: ApprovalChoice::Approve,
                        },
                        Utc::now(),
                    )
                    .unwrap();
                break;
            }
            assert!(Instant::now() < deadline, "approval was not requested");
            std::thread::sleep(Duration::from_millis(10));
        }
        let result = worker.join().unwrap();
        assert_eq!(result.status, crate::runtime::ProviderToolStatus::Success);
        assert_eq!(result.data.unwrap()["text"], "export const value = 1;\n");
        let events = events.lock().unwrap();
        assert!(events.iter().any(|event| matches!(
            event.kind,
            TaskEventKind::ApprovalResolved {
                resolution: ApprovalEventResolution::Approved,
                ..
            }
        )));
        assert!(events.iter().any(|event| matches!(
            &event.kind,
            TaskEventKind::ToolFinished { status, .. } if status == "success"
        )));
        drop(events);
        let receipts = broker_receipts(data.path(), "session");
        assert_eq!(
            receipts
                .iter()
                .map(|receipt| receipt["resultCode"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["prepared", "success"]
        );
        assert!(receipts.iter().all(|receipt| {
            receipt["tool"] == "read_project_text"
                && receipt["path"] == "src/main.ts"
                && receipt["actor"] == "user"
                && receipt["decision"] == "approved"
                && receipt.get("summary").is_none()
        }));
    }

    #[test]
    fn expired_approved_plans_never_start_or_execute_tools() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("src")).unwrap();
        std::fs::write(project.path().join("src/main.ts"), "original\n").unwrap();
        let events = Arc::new(Mutex::new(Vec::<TaskEvent>::new()));
        let captured = events.clone();
        let check_tasks = Arc::new(Mutex::new(HashSet::new()));
        let broker = BackendToolBroker {
            state_root: data.path().to_path_buf(),
            project_root: WorkspacePolicy::validate_root(project.path()).unwrap(),
            project_id: "project".into(),
            task_id: "task".into(),
            session_id: "session".into(),
            runtime: "openai-compatible".into(),
            packet_scope: None,
            approval_store: Arc::new(ApprovalStore::default()),
            writer_lease: Arc::new(Mutex::new(WriterLease::default())),
            check_tasks: check_tasks.clone(),
            cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
            emit: Arc::new(move |event| {
                captured.lock().unwrap().push(event);
                Ok(())
            }),
        };
        let calls = [
            ToolCall::ReadProjectText(crate::tool_broker::ReadProjectTextArgs {
                path: "src/main.ts".into(),
            }),
            ToolCall::WriteProjectText(crate::tool_broker::WriteProjectTextArgs {
                path: "src/created.ts".into(),
                content: "created\n".into(),
                expected_sha256: None,
                create_only: Some(true),
            }),
            ToolCall::RunProjectCheck(crate::tool_broker::RunProjectCheckArgs {
                check_id: crate::tool_broker::CheckId::GitStatus,
            }),
        ];
        let expired_at = Utc::now() - chrono::Duration::seconds(1);

        for (index, call) in calls.into_iter().enumerate() {
            let plan = ToolPlan::try_from(ToolPlanInput {
                task_id: "task".into(),
                session_id: "session".into(),
                project_id: "project".into(),
                runtime: "openai-compatible".into(),
                call_id: format!("call-{index}"),
                call,
            })
            .unwrap();
            let result = broker.execute(plan, None, None, expired_at, expired_at);
            assert_eq!(result.status, crate::runtime::ProviderToolStatus::Failed);
            assert_eq!(result.code.as_deref(), Some("approval_expired"));
        }

        assert_eq!(
            std::fs::read_to_string(project.path().join("src/main.ts")).unwrap(),
            "original\n"
        );
        assert!(!project.path().join("src/created.ts").exists());
        assert!(check_tasks.lock().unwrap().is_empty());
        assert!(events.lock().unwrap().is_empty());
        let receipts = broker_receipts(data.path(), "session");
        assert_eq!(receipts.len(), 3);
        assert!(receipts.iter().all(|receipt| {
            receipt["decision"] == "expired"
                && receipt["actor"] == "system"
                && receipt["resultCode"] == "approval_expired"
        }));
    }

    #[test]
    fn provider_broker_fails_closed_when_preexecution_receipt_cannot_be_persisted() {
        let data = tempfile::tempdir().unwrap();
        let blocked_state_root = data.path().join("not-a-directory");
        std::fs::write(&blocked_state_root, "blocks receipt storage").unwrap();
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("src")).unwrap();
        std::fs::write(project.path().join("src/main.ts"), "private project text\n").unwrap();
        let check_tasks = Arc::new(Mutex::new(HashSet::new()));
        let broker = BackendToolBroker {
            state_root: blocked_state_root,
            project_root: WorkspacePolicy::validate_root(project.path()).unwrap(),
            project_id: "project".into(),
            task_id: "task".into(),
            session_id: "session".into(),
            runtime: "openai-compatible".into(),
            packet_scope: None,
            approval_store: Arc::new(ApprovalStore::default()),
            writer_lease: Arc::new(Mutex::new(WriterLease::default())),
            check_tasks: check_tasks.clone(),
            cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
            emit: Arc::new(|_| Ok(())),
        };
        let calls = [
            ToolCall::ListProjectFiles(crate::tool_broker::ListProjectFilesArgs {
                prefix: Some("src".into()),
                depth: Some(1),
            }),
            ToolCall::ReadProjectText(crate::tool_broker::ReadProjectTextArgs {
                path: "src/main.ts".into(),
            }),
            ToolCall::RunProjectCheck(crate::tool_broker::RunProjectCheckArgs {
                check_id: crate::tool_broker::CheckId::GitStatus,
            }),
        ];

        for (index, call) in calls.into_iter().enumerate() {
            let plan = ToolPlan::try_from(ToolPlanInput {
                task_id: "task".into(),
                session_id: "session".into(),
                project_id: "project".into(),
                runtime: "openai-compatible".into(),
                call_id: format!("call-{index}"),
                call,
            })
            .unwrap();
            let result = broker.execute(
                plan,
                None,
                None,
                Utc::now(),
                Utc::now() + chrono::Duration::seconds(300),
            );
            assert_eq!(result.status, crate::runtime::ProviderToolStatus::Failed);
            assert!(result.data.is_none());
        }

        assert!(check_tasks.lock().unwrap().is_empty());
    }

    #[test]
    fn provider_broker_receipts_use_normalized_paths_for_equivalent_inputs() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("src")).unwrap();
        std::fs::write(project.path().join("src/main.ts"), "text\n").unwrap();
        let broker = BackendToolBroker {
            state_root: data.path().to_path_buf(),
            project_root: WorkspacePolicy::validate_root(project.path()).unwrap(),
            project_id: "project".into(),
            task_id: "task".into(),
            session_id: "session".into(),
            runtime: "openai-compatible".into(),
            packet_scope: None,
            approval_store: Arc::new(ApprovalStore::default()),
            writer_lease: Arc::new(Mutex::new(WriterLease::default())),
            check_tasks: Arc::new(Mutex::new(HashSet::new())),
            cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
            emit: Arc::new(|_| Ok(())),
        };
        let calls = [
            ToolCall::ListProjectFiles(crate::tool_broker::ListProjectFilesArgs {
                prefix: Some("src\\.".into()),
                depth: Some(1),
            }),
            ToolCall::ReadProjectText(crate::tool_broker::ReadProjectTextArgs {
                path: "src\\.\\main.ts".into(),
            }),
        ];

        for (index, call) in calls.into_iter().enumerate() {
            let mut plan = ToolPlan::try_from(ToolPlanInput {
                task_id: "task".into(),
                session_id: "session".into(),
                project_id: "project".into(),
                runtime: "openai-compatible".into(),
                call_id: format!("call-{index}"),
                call,
            })
            .unwrap();
            if let ToolCall::ReadProjectText(arguments) = &plan.call {
                let preimage = FileBroker::new(
                    broker.project_root.clone(),
                    Storage::new(&broker.state_root),
                )
                .read(&arguments.path, true)
                .unwrap();
                plan.bind_approved_read(broker.project_root.as_path(), preimage.sha256)
                    .unwrap();
            }
            let result = broker.execute(
                plan,
                None,
                None,
                Utc::now(),
                Utc::now() + chrono::Duration::seconds(300),
            );
            assert_eq!(result.status, crate::runtime::ProviderToolStatus::Success);
        }

        let receipts = broker_receipts(data.path(), "session");
        assert_eq!(receipts.len(), 4);
        assert_eq!(receipts[0]["path"], "src");
        assert_eq!(receipts[1]["path"], "src");
        assert_eq!(receipts[2]["path"], "src/main.ts");
        assert_eq!(receipts[3]["path"], "src/main.ts");
    }

    #[test]
    fn invalid_list_paths_use_a_fixed_sanitized_receipt_marker() {
        for (raw_path, forbidden_fragments) in [
            ("../private", &["..", "private"][..]),
            (r"C:\private", &["C:", "private"][..]),
            ("CON", &["CON"][..]),
            ("/absolute-private", &["absolute-private"][..]),
        ] {
            let data = tempfile::tempdir().unwrap();
            let project = tempfile::tempdir().unwrap();
            let broker = BackendToolBroker {
                state_root: data.path().to_path_buf(),
                project_root: WorkspacePolicy::validate_root(project.path()).unwrap(),
                project_id: "project".into(),
                task_id: "task".into(),
                session_id: "session".into(),
                runtime: "openai-compatible".into(),
                packet_scope: None,
                approval_store: Arc::new(ApprovalStore::default()),
                writer_lease: Arc::new(Mutex::new(WriterLease::default())),
                check_tasks: Arc::new(Mutex::new(HashSet::new())),
                cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
                emit: Arc::new(|_| Ok(())),
            };
            let plan = ToolPlan::try_from(ToolPlanInput {
                task_id: "task".into(),
                session_id: "session".into(),
                project_id: "project".into(),
                runtime: "openai-compatible".into(),
                call_id: "list-invalid".into(),
                call: ToolCall::ListProjectFiles(crate::tool_broker::ListProjectFilesArgs {
                    prefix: Some(raw_path.into()),
                    depth: Some(1),
                }),
            })
            .unwrap();

            let result = broker.execute(
                plan,
                None,
                None,
                Utc::now(),
                Utc::now() + chrono::Duration::seconds(300),
            );

            assert_eq!(result.status, crate::runtime::ProviderToolStatus::Failed);
            assert_eq!(result.code.as_deref(), Some("workspace_path_escape"));
            let receipts = broker_receipts(data.path(), "session");
            assert_eq!(receipts.len(), 2);
            assert_eq!(receipts[0]["resultCode"], "prepared");
            assert_eq!(receipts[1]["resultCode"], "workspace_path_escape");
            assert!(receipts.iter().all(|receipt| {
                receipt["path"] == "[path-unavailable]"
                    && receipt["decision"] == "auto_allowed"
                    && receipt["actor"] == "policy"
            }));
            let serialized = serde_json::to_string(&receipts).unwrap();
            assert!(forbidden_fragments
                .iter()
                .all(|fragment| !serialized.contains(fragment)));
        }
    }

    #[test]
    fn invalid_read_paths_use_the_same_marker_before_execution() {
        let denied_data = tempfile::tempdir().unwrap();
        let denied_project = tempfile::tempdir().unwrap();
        let denied_events = Arc::new(Mutex::new(Vec::<TaskEvent>::new()));
        let denied_capture = denied_events.clone();
        let denied_broker = Arc::new(BackendToolBroker {
            state_root: denied_data.path().to_path_buf(),
            project_root: WorkspacePolicy::validate_root(denied_project.path()).unwrap(),
            project_id: "project".into(),
            task_id: "task".into(),
            session_id: "denied-session".into(),
            runtime: "openai-compatible".into(),
            packet_scope: None,
            approval_store: Arc::new(ApprovalStore::default()),
            writer_lease: Arc::new(Mutex::new(WriterLease::default())),
            check_tasks: Arc::new(Mutex::new(HashSet::new())),
            cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
            emit: Arc::new(move |event| {
                denied_capture.lock().unwrap().push(event);
                Ok(())
            }),
        });
        let denied_call = ToolCall::ReadProjectText(crate::tool_broker::ReadProjectTextArgs {
            path: "../private".into(),
        });
        let denied_result = denied_broker.invoke(ProviderToolInvocation {
            task_id: "task".into(),
            session_id: "denied-session".into(),
            call_id: "denied-invalid".into(),
            call: denied_call,
        });
        assert_eq!(
            denied_result.status,
            crate::runtime::ProviderToolStatus::Failed
        );
        assert_eq!(denied_result.code.as_deref(), Some("workspace_path_escape"));
        assert!(denied_events.lock().unwrap().is_empty());

        let expired_data = tempfile::tempdir().unwrap();
        let expired_project = tempfile::tempdir().unwrap();
        let expired_broker = BackendToolBroker {
            state_root: expired_data.path().to_path_buf(),
            project_root: WorkspacePolicy::validate_root(expired_project.path()).unwrap(),
            project_id: "project".into(),
            task_id: "task".into(),
            session_id: "expired-session".into(),
            runtime: "openai-compatible".into(),
            packet_scope: None,
            approval_store: Arc::new(ApprovalStore::default()),
            writer_lease: Arc::new(Mutex::new(WriterLease::default())),
            check_tasks: Arc::new(Mutex::new(HashSet::new())),
            cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
            emit: Arc::new(|_| Ok(())),
        };
        let expired_plan = ToolPlan::try_from(ToolPlanInput {
            task_id: "task".into(),
            session_id: "expired-session".into(),
            project_id: "project".into(),
            runtime: "openai-compatible".into(),
            call_id: "expired-invalid".into(),
            call: ToolCall::ReadProjectText(crate::tool_broker::ReadProjectTextArgs {
                path: r"C:\private".into(),
            }),
        })
        .unwrap();
        let expired_at = Utc::now() - chrono::Duration::seconds(1);
        let expired_result =
            expired_broker.execute(expired_plan, None, None, expired_at, expired_at);
        assert_eq!(
            expired_result.status,
            crate::runtime::ProviderToolStatus::Failed
        );
        assert_eq!(expired_result.code.as_deref(), Some("approval_expired"));

        let cancelled_data = tempfile::tempdir().unwrap();
        let cancelled_project = tempfile::tempdir().unwrap();
        let cancelled_events = Arc::new(Mutex::new(Vec::<TaskEvent>::new()));
        let cancelled_capture = cancelled_events.clone();
        let cancelled_broker = BackendToolBroker {
            state_root: cancelled_data.path().to_path_buf(),
            project_root: WorkspacePolicy::validate_root(cancelled_project.path()).unwrap(),
            project_id: "project".into(),
            task_id: "task".into(),
            session_id: "cancelled-session".into(),
            runtime: "openai-compatible".into(),
            packet_scope: None,
            approval_store: Arc::new(ApprovalStore::default()),
            writer_lease: Arc::new(Mutex::new(WriterLease::default())),
            check_tasks: Arc::new(Mutex::new(HashSet::new())),
            cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
            emit: Arc::new(move |event| {
                cancelled_capture.lock().unwrap().push(event);
                Ok(())
            }),
        };
        let cancelled_call = ToolCall::ReadProjectText(crate::tool_broker::ReadProjectTextArgs {
            path: "CON".into(),
        });
        let cancelled_result = cancelled_broker.invoke(ProviderToolInvocation {
            task_id: "task".into(),
            session_id: "cancelled-session".into(),
            call_id: "cancelled-invalid".into(),
            call: cancelled_call,
        });
        assert_eq!(
            cancelled_result.status,
            crate::runtime::ProviderToolStatus::Failed
        );
        assert_eq!(
            cancelled_result.code.as_deref(),
            Some("workspace_path_escape")
        );
        assert!(!cancelled_events
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event.kind, TaskEventKind::ToolStarted { .. })));

        for (data, session_id, secret_fragment, decision, actor, result_code) in [
            (
                &denied_data,
                "denied-session",
                "private",
                "rejected",
                "system",
                "workspace_path_escape",
            ),
            (
                &expired_data,
                "expired-session",
                "private",
                "expired",
                "system",
                "approval_expired",
            ),
            (
                &cancelled_data,
                "cancelled-session",
                "CON",
                "rejected",
                "system",
                "workspace_path_escape",
            ),
        ] {
            let receipts = broker_receipts(data.path(), session_id);
            assert_eq!(receipts.len(), 1);
            assert_eq!(receipts[0]["path"], "[path-unavailable]");
            assert_eq!(receipts[0]["decision"], decision);
            assert_eq!(receipts[0]["actor"], actor);
            assert_eq!(receipts[0]["resultCode"], result_code);
            let serialized = serde_json::to_string(&receipts).unwrap();
            assert!(!serialized.contains(secret_fragment));
        }
    }

    #[test]
    fn failed_project_check_receipt_keeps_terminal_metadata() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let canonical = WorkspacePolicy::validate_root(project.path()).unwrap();
        std::fs::remove_dir(project.path()).unwrap();
        let broker = BackendToolBroker {
            state_root: data.path().to_path_buf(),
            project_root: canonical,
            project_id: "project".into(),
            task_id: "task".into(),
            session_id: "session".into(),
            runtime: "openai-compatible".into(),
            packet_scope: None,
            approval_store: Arc::new(ApprovalStore::default()),
            writer_lease: Arc::new(Mutex::new(WriterLease::default())),
            check_tasks: Arc::new(Mutex::new(HashSet::new())),
            cancelled_tasks: Arc::new(Mutex::new(HashSet::new())),
            emit: Arc::new(|_| Ok(())),
        };
        let plan = ToolPlan::try_from(ToolPlanInput {
            task_id: "task".into(),
            session_id: "session".into(),
            project_id: "project".into(),
            runtime: "openai-compatible".into(),
            call_id: "check-failure".into(),
            call: ToolCall::RunProjectCheck(crate::tool_broker::RunProjectCheckArgs {
                check_id: crate::tool_broker::CheckId::GitStatus,
            }),
        })
        .unwrap();

        let result = broker.execute(
            plan,
            None,
            None,
            Utc::now(),
            Utc::now() + chrono::Duration::seconds(300),
        );
        assert_eq!(result.status, crate::runtime::ProviderToolStatus::Failed);
        let receipts = broker_receipts(data.path(), "session");
        assert_eq!(receipts.len(), 2);
        let terminal = receipts.last().unwrap();
        assert_eq!(terminal["resultCode"], result.code.unwrap());
        assert!(terminal["durationMs"].as_u64().is_some());
        assert_eq!(terminal["timedOut"], false);
        assert_eq!(terminal["cancelled"], false);
        assert_eq!(terminal["truncated"], false);
    }

    #[test]
    fn synchronous_terminal_event_does_not_leave_a_runtime_handle() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join("Assets")).unwrap();
        std::fs::create_dir(project.path().join("ProjectSettings")).unwrap();
        std::fs::write(
            project.path().join("ProjectSettings/ProjectVersion.txt"),
            "m_EditorVersion: 6000.3.10f1",
        )
        .unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(project.path())
            .status()
            .unwrap()
            .success());
        let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
        backend.codex = CodexCliAdapter::sync_completed_for_tests();
        let registered = backend
            .register_project(RegisterProjectRequest {
                path: project.path().display().to_string(),
            })
            .unwrap();
        let session = backend
            .create_session(CreateSessionRequest {
                project_id: registered.id,
                title: "Synchronous completion".into(),
                runtime: "codex-cli".into(),
                locale: "en-US".into(),
            })
            .unwrap();

        let started = backend
            .start_task(StartTaskRequest {
                session_id: session.id,
                prompt: "Complete synchronously".into(),
                model: None,
                provider_id: None,
                credential: None,
                skill_ids: None,
            })
            .unwrap();

        assert_eq!(
            backend.list_sessions().unwrap()[0].status,
            TaskStatus::Completed
        );
        assert!(!backend
            .handles
            .lock()
            .unwrap()
            .contains_key(&started.task_id));
    }

    #[test]
    fn unavailable_codex_start_rolls_back_unconfirmed_first_turn() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join("Assets")).unwrap();
        std::fs::create_dir(project.path().join("ProjectSettings")).unwrap();
        std::fs::write(
            project.path().join("ProjectSettings/ProjectVersion.txt"),
            "m_EditorVersion: 6000.3.10f1",
        )
        .unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(project.path())
            .status()
            .unwrap()
            .success());
        let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
        backend.codex = CodexCliAdapter::unavailable_for_tests();
        let registered = backend
            .register_project(RegisterProjectRequest {
                path: project.path().display().to_string(),
            })
            .unwrap();
        let session = backend
            .create_session(CreateSessionRequest {
                project_id: registered.id,
                title: "Retryable".into(),
                runtime: "codex-cli".into(),
                locale: "en-US".into(),
            })
            .unwrap();
        let request = |model: Option<&str>| StartTaskRequest {
            session_id: session.id.clone(),
            prompt: "No real process".into(),
            model: model.map(str::to_owned),
            provider_id: None,
            credential: None,
            skill_ids: None,
        };

        assert_eq!(
            backend.start_task(request(None)).unwrap_err().code,
            "runtime_unavailable"
        );
        let recovered = backend.list_sessions().unwrap().pop().unwrap();
        assert_eq!(recovered.status, TaskStatus::Idle);
        assert!(recovered.active_task_id.is_none());
        assert!(recovered.messages.is_empty());
        assert_eq!(
            backend
                .start_task(request(Some("--invalid")))
                .unwrap_err()
                .code,
            "runtime_request"
        );
        assert_eq!(
            backend.send_session_turn(request(None)).unwrap_err().code,
            "resume_unavailable"
        );
    }

    #[test]
    fn persistence_failure_quarantines_one_task_and_keeps_other_sessions_usable() {
        let data = tempfile::tempdir().unwrap();
        let storage = Storage::new(data.path());
        let make = |id: &str| SessionState {
            snapshot: SessionSnapshot {
                schema_version: 2,
                id: id.into(),
                project_id: "project".into(),
                title: id.into(),
                runtime: "codex-cli".into(),
                locale: "en-US".into(),
                created_at: "now".into(),
                updated_at: "now".into(),
                status: TaskStatus::Running,
                active_task_id: Some(format!("task-{id}")),
                thread_id: None,
                revision: 1,
                pinned_at: None,
                unread: false,
                archived_at: None,
                forked_from_session_id: None,
                pending_fork_thread_id: None,
                messages: vec![],
            },
            sequence: 1,
            baseline: None,
            results: vec![],
            delta: String::new(),
        };
        let mut sessions = HashMap::new();
        sessions.insert("one".into(), make("one"));
        sessions.insert("two".into(), make("two"));
        for state in sessions.values() {
            storage.write_session_snapshot(&state.snapshot).unwrap();
            storage
                .write_session_results(&state.snapshot.id, &[])
                .unwrap();
        }
        let mut core = Core {
            storage,
            sessions,
            schedules: Vec::new(),
        };
        let broken = data.path().join("sessions/one/events.jsonl");
        std::fs::create_dir_all(&broken).unwrap();
        let failed_event = TaskEvent::new(
            "task-one",
            "one",
            2,
            "now",
            "codex-cli",
            TaskEventKind::AssistantDelta { text: "one".into() },
        );
        let error = core.accept(&failed_event).unwrap_err();
        assert_eq!(error.code, "state_unreadable");
        let failure = core.quarantine_task(&failed_event);
        assert!(matches!(failure.kind, TaskEventKind::TaskFailed { .. }));
        assert_eq!(core.sessions["one"].snapshot.status, TaskStatus::Failed);
        assert_eq!(core.sessions["two"].snapshot.status, TaskStatus::Running);

        let other_event = TaskEvent::new(
            "task-two",
            "two",
            2,
            "now",
            "codex-cli",
            TaskEventKind::AssistantDelta { text: "two".into() },
        );
        assert!(core.accept(&other_event).unwrap());
    }

    #[test]
    fn cumulative_delta_bound_rejects_candidate_before_event_append() {
        let data = tempfile::tempdir().unwrap();
        let storage = Storage::new(data.path());
        let snapshot = SessionSnapshot {
            schema_version: 2,
            id: "session".into(),
            project_id: "project".into(),
            title: "Session".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
            created_at: "now".into(),
            updated_at: "now".into(),
            status: TaskStatus::Running,
            active_task_id: Some("task".into()),
            thread_id: None,
            revision: 1,
            pinned_at: None,
            unread: false,
            archived_at: None,
            forked_from_session_id: None,
            pending_fork_thread_id: None,
            messages: vec![],
        };
        storage.write_session_snapshot(&snapshot).unwrap();
        storage.write_session_results(&snapshot.id, &[]).unwrap();
        let mut sessions = HashMap::new();
        sessions.insert(
            snapshot.id.clone(),
            SessionState {
                snapshot,
                sequence: 1,
                baseline: None,
                results: vec![],
                delta: "x".repeat(256 * 1024),
            },
        );
        let mut core = Core {
            storage,
            sessions,
            schedules: Vec::new(),
        };
        let event = TaskEvent::new(
            "task",
            "session",
            2,
            "now",
            "codex-cli",
            TaskEventKind::AssistantDelta { text: "y".into() },
        );
        assert_eq!(core.accept(&event).unwrap_err().code, "message_bounds");
        assert!(core.storage.read_events("session").is_err());
        assert_eq!(core.sessions["session"].delta.len(), 256 * 1024);
    }

    #[test]
    fn snapshot_persistence_failure_keeps_event_for_restart_recovery() {
        let data = tempfile::tempdir().unwrap();
        let storage = Storage::new(data.path());
        let snapshot = SessionSnapshot {
            schema_version: 2,
            id: "session".into(),
            project_id: "project".into(),
            title: "Session".into(),
            runtime: "codex-cli".into(),
            locale: "en-US".into(),
            created_at: "now".into(),
            updated_at: "now".into(),
            status: TaskStatus::Running,
            active_task_id: Some("task".into()),
            thread_id: None,
            revision: 1,
            pinned_at: None,
            unread: false,
            archived_at: None,
            forked_from_session_id: None,
            pending_fork_thread_id: None,
            messages: vec![],
        };
        storage.write_session_snapshot(&snapshot).unwrap();
        storage.write_session_results(&snapshot.id, &[]).unwrap();
        let mut sessions = HashMap::new();
        sessions.insert(
            snapshot.id.clone(),
            SessionState {
                snapshot,
                sequence: 1,
                baseline: None,
                results: vec![],
                delta: String::new(),
            },
        );
        let mut core = Core {
            storage,
            sessions,
            schedules: Vec::new(),
        };
        let snapshot_path = data.path().join("sessions/session/snapshot.json");
        std::fs::remove_file(&snapshot_path).unwrap();
        std::fs::create_dir(&snapshot_path).unwrap();
        let event = TaskEvent::new(
            "task",
            "session",
            2,
            "now",
            "codex-cli",
            TaskEventKind::AssistantDelta {
                text: "delta".into(),
            },
        );
        assert!(core.accept(&event).is_err());
        assert_eq!(core.storage.read_events("session").unwrap().len(), 1);
    }

    #[test]
    fn synchronous_start_event_failure_is_returned_and_handle_is_cancelled() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join("Assets")).unwrap();
        std::fs::create_dir(project.path().join("ProjectSettings")).unwrap();
        std::fs::write(
            project.path().join("ProjectSettings/ProjectVersion.txt"),
            "m_EditorVersion: 6000.3.10f1",
        )
        .unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(project.path())
            .status()
            .unwrap()
            .success());
        let mut backend = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
        backend.codex = CodexCliAdapter::sync_started_for_tests();
        let registered = backend
            .register_project(RegisterProjectRequest {
                path: project.path().display().to_string(),
            })
            .unwrap();
        let session = backend
            .create_session(CreateSessionRequest {
                project_id: registered.id,
                title: "Sync failure".into(),
                runtime: "codex-cli".into(),
                locale: "en-US".into(),
            })
            .unwrap();
        let events = data
            .path()
            .join("sessions")
            .join(&session.id)
            .join("events.jsonl");
        std::fs::create_dir(&events).unwrap();
        let error = backend
            .start_task(StartTaskRequest {
                session_id: session.id.clone(),
                prompt: "sync".into(),
                model: None,
                provider_id: None,
                credential: None,
                skill_ids: None,
            })
            .unwrap_err();
        assert_eq!(error.code, "state_unreadable");
        let recovered = backend.list_sessions().unwrap().pop().unwrap();
        assert_eq!(recovered.status, TaskStatus::Idle);
        assert!(recovered.active_task_id.is_none());
    }

    #[test]
    fn facade_fixture_persists_before_delivery_and_resumes_confirmed_thread() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join("Assets")).unwrap();
        std::fs::create_dir(project.path().join("ProjectSettings")).unwrap();
        std::fs::write(
            project.path().join("ProjectSettings/ProjectVersion.txt"),
            "m_EditorVersion: 6000.3.10f1",
        )
        .unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(project.path())
            .status()
            .unwrap()
            .success());
        let observed = Arc::new(Mutex::new(Vec::new()));
        let captured = observed.clone();
        let storage_root = data.path().to_path_buf();
        let mut backend = GameStudioBackend::open(
            data.path(),
            Arc::new(move |event| {
                let storage = Storage::new(&storage_root);
                assert!(storage
                    .read_events(&event.session_id)
                    .unwrap()
                    .iter()
                    .any(|saved| saved == &event));
                if matches!(event.kind, TaskEventKind::AssistantDelta { .. }) {
                    assert_eq!(
                        storage
                            .read_session_snapshot(&event.session_id)
                            .unwrap()
                            .thread_id
                            .as_deref(),
                        Some("thread-fixture")
                    );
                }
                captured.lock().unwrap().push(event);
            }),
        )
        .unwrap();
        backend.codex = CodexCliAdapter::fixture_for_tests();
        let registered = backend
            .register_project(RegisterProjectRequest {
                path: project.path().display().to_string(),
            })
            .unwrap();
        let session = backend
            .create_session(CreateSessionRequest {
                project_id: registered.id.clone(),
                title: "Fixture".into(),
                runtime: "codex-cli".into(),
                locale: "en-US".into(),
            })
            .unwrap();
        assert!(!backend
            .list_project_files(ProjectFilesRequest {
                project_id: registered.id.clone()
            })
            .unwrap()
            .is_empty());
        assert!(backend
            .read_project_file(ReadProjectFileRequest {
                project_id: registered.id,
                path: "../outside".into()
            })
            .is_err());
        let request = || StartTaskRequest {
            session_id: session.id.clone(),
            prompt: "Fixture only".into(),
            model: None,
            provider_id: None,
            credential: None,
            skill_ids: None,
        };
        assert_eq!(
            backend.send_session_turn(request()).unwrap_err().code,
            "resume_unavailable"
        );
        for turn in 0..2 {
            let started = if turn == 0 {
                backend.start_task(request()).unwrap()
            } else {
                backend.send_session_turn(request()).unwrap()
            };
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if observed.lock().unwrap().iter().any(|e| {
                    e.task_id == started.task_id && matches!(e.kind, TaskEventKind::TaskCompleted)
                }) {
                    break;
                }
                assert!(Instant::now() < deadline, "fixture did not complete");
                std::thread::sleep(Duration::from_millis(10));
            }
            backend
                .cancel_task(CancelTaskRequest {
                    task_id: started.task_id,
                })
                .unwrap();
        }
        let results = backend
            .get_session_results(SessionRequest {
                session_id: session.id.clone(),
            })
            .unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].exit_code, 3);
        assert!(results[0].artifact_path.is_none());
        assert_eq!(backend.list_sessions().unwrap()[0].messages.len(), 4);
        assert_eq!(
            backend.list_sessions().unwrap()[0].status,
            TaskStatus::Completed
        );
        drop(backend);
        let reopened = GameStudioBackend::open(data.path(), Arc::new(|_| {})).unwrap();
        assert_eq!(reopened.list_sessions().unwrap()[0].messages.len(), 4);
        assert_eq!(
            Storage::new(data.path())
                .read_session_snapshot(&session.id)
                .unwrap()
                .thread_id
                .as_deref(),
            Some("thread-fixture")
        );
    }
}
