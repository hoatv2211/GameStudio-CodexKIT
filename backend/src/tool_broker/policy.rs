use super::model::{ToolCall, ToolName};
use crate::state::AppError;
use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

pub const APPROVAL_TTL_SECONDS: i64 = 5 * 60;
pub const MAX_TOOL_CALLS_PER_RESPONSE: usize = 4;
pub const MAX_TOOL_ROUNDS_PER_TASK: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyDecision {
    AutoAllow,
    RequireApproval,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolPlanInput {
    pub task_id: String,
    pub session_id: String,
    pub project_id: String,
    pub runtime: String,
    pub call_id: String,
    pub call: ToolCall,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolPlan {
    pub task_id: String,
    pub session_id: String,
    pub project_id: String,
    pub runtime: String,
    pub call_id: String,
    pub tool_name: ToolName,
    pub call: ToolCall,
    pub normalized_arguments: serde_json::Value,
    pub target_paths: Vec<String>,
    pub risk: RiskLevel,
    pub decision: PolicyDecision,
    pub plan_digest: String,
    pub read_preimage_sha256: Option<String>,
    pub project_root_identity: Option<String>,
}

impl TryFrom<ToolPlanInput> for ToolPlan {
    type Error = AppError;

    fn try_from(input: ToolPlanInput) -> Result<Self, Self::Error> {
        for value in [
            &input.task_id,
            &input.session_id,
            &input.project_id,
            &input.runtime,
            &input.call_id,
        ] {
            if value.is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
                return Err(AppError::new(
                    "tool_context_invalid",
                    "Tool planning context is invalid.",
                ));
            }
        }
        let tool_name = input.call.name();
        let normalized_arguments = input.call.normalized_arguments();
        let target_paths = input.call.target_paths();
        let (risk, decision) = policy_for(tool_name);
        let plan_digest = compute_plan_digest(
            &input.task_id,
            &input.session_id,
            &input.project_id,
            &input.runtime,
            &input.call_id,
            tool_name,
            &normalized_arguments,
            &target_paths,
            None,
            None,
        )?;
        Ok(Self {
            task_id: input.task_id,
            session_id: input.session_id,
            project_id: input.project_id,
            runtime: input.runtime,
            call_id: input.call_id,
            tool_name,
            call: input.call,
            normalized_arguments,
            target_paths,
            risk,
            decision,
            plan_digest,
            read_preimage_sha256: None,
            project_root_identity: None,
        })
    }
}

impl ToolPlan {
    pub fn requires_approval(&self) -> bool {
        self.decision == PolicyDecision::RequireApproval
    }

    pub(crate) fn bind_approved_read(
        &mut self,
        root: &Path,
        preimage_sha256: String,
    ) -> Result<(), AppError> {
        if !matches!(self.call, ToolCall::ReadProjectText(_)) {
            return Err(AppError::new(
                "tool_plan_binding_invalid",
                "Only project reads may use a read approval binding.",
            ));
        }
        self.read_preimage_sha256 = Some(preimage_sha256);
        self.project_root_identity = Some(project_root_identity(root)?);
        self.plan_digest = self.recompute_digest()?;
        Ok(())
    }

    pub(crate) fn verify_read_binding(
        &self,
        root: &Path,
        observed_sha256: &str,
    ) -> Result<(), AppError> {
        self.verify_integrity()?;
        let root_identity = project_root_identity(root)?;
        if matches!(self.call, ToolCall::ReadProjectText(_))
            && self.read_preimage_sha256.as_deref() == Some(observed_sha256)
            && self.project_root_identity.as_deref() == Some(root_identity.as_str())
        {
            Ok(())
        } else {
            Err(AppError::new(
                "tool_target_drift",
                "Workspace file changed after approval was requested.",
            ))
        }
    }

    fn recompute_digest(&self) -> Result<String, AppError> {
        compute_plan_digest(
            &self.task_id,
            &self.session_id,
            &self.project_id,
            &self.runtime,
            &self.call_id,
            self.call.name(),
            &self.call.normalized_arguments(),
            &self.call.target_paths(),
            self.read_preimage_sha256.as_deref(),
            self.project_root_identity.as_deref(),
        )
    }

    fn verify_integrity(&self) -> Result<(), AppError> {
        let tool_name = self.call.name();
        let normalized_arguments = self.call.normalized_arguments();
        let target_paths = self.call.target_paths();
        let (risk, decision) = policy_for(tool_name);
        let digest = self.recompute_digest()?;
        if self.tool_name != tool_name
            || self.normalized_arguments != normalized_arguments
            || self.target_paths != target_paths
            || self.risk != risk
            || self.decision != decision
            || self.plan_digest != digest
        {
            return Err(AppError::new(
                "tool_plan_digest_mismatch",
                "The tool plan changed after its digest was created.",
            ));
        }
        Ok(())
    }
}

fn policy_for(tool_name: ToolName) -> (RiskLevel, PolicyDecision) {
    match tool_name {
        ToolName::ListProjectFiles => (RiskLevel::Low, PolicyDecision::AutoAllow),
        ToolName::ReadProjectText | ToolName::RunProjectCheck => {
            (RiskLevel::Medium, PolicyDecision::RequireApproval)
        }
        ToolName::WriteProjectText => (RiskLevel::High, PolicyDecision::RequireApproval),
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_plan_digest(
    task_id: &str,
    session_id: &str,
    project_id: &str,
    runtime: &str,
    call_id: &str,
    tool_name: ToolName,
    normalized_arguments: &serde_json::Value,
    target_paths: &[String],
    read_preimage_sha256: Option<&str>,
    project_root_identity: Option<&str>,
) -> Result<String, AppError> {
    let digest_input = serde_json::json!({
        "taskId": task_id,
        "sessionId": session_id,
        "projectId": project_id,
        "runtime": runtime,
        "callId": call_id,
        "toolName": tool_name.as_str(),
        "arguments": normalized_arguments,
        "targetPaths": target_paths,
        "readPreimageSha256": read_preimage_sha256,
        "projectRootIdentity": project_root_identity,
    });
    let encoded = serde_json::to_vec(&digest_input).map_err(|_| {
        AppError::new(
            "tool_plan_encode",
            "The normalized tool plan could not be encoded.",
        )
    })?;
    Ok(format!("{:x}", Sha256::digest(encoded)))
}

#[cfg(unix)]
fn project_root_identity(root: &Path) -> Result<String, AppError> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::symlink_metadata(root).map_err(|_| {
        AppError::new(
            "workspace_root_changed",
            "Workspace root changed during approval.",
        )
    })?;
    Ok(format!("unix:{}:{}", metadata.dev(), metadata.ino()))
}

#[cfg(windows)]
fn project_root_identity(root: &Path) -> Result<String, AppError> {
    use std::os::windows::fs::MetadataExt;
    let canonical = std::fs::canonicalize(root).map_err(|_| {
        AppError::new(
            "workspace_root_changed",
            "Workspace root changed during approval.",
        )
    })?;
    let metadata = std::fs::symlink_metadata(root).map_err(|_| {
        AppError::new(
            "workspace_root_changed",
            "Workspace root changed during approval.",
        )
    })?;
    Ok(format!(
        "windows:{}:{}:{}",
        canonical.to_string_lossy(),
        metadata.creation_time(),
        metadata.file_attributes()
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalChoice {
    Approve,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalDecision {
    pub approval_id: String,
    pub task_id: String,
    pub session_id: String,
    pub project_id: String,
    pub plan_digest: String,
    pub revision: u64,
    pub choice: ApprovalChoice,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PendingApproval {
    pub approval_id: String,
    pub call_id: String,
    pub task_id: String,
    pub session_id: String,
    pub project_id: String,
    pub runtime: String,
    pub tool_name: ToolName,
    pub risk: RiskLevel,
    pub normalized_arguments: serde_json::Value,
    pub target_paths: Vec<String>,
    pub plan_digest: String,
    pub revision: u64,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ApprovalResolution {
    Approved(ToolPlan),
    Denied(ToolPlan),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ApprovalPoll {
    Pending(PendingApproval),
    Resolved(ApprovalResolution),
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
enum ApprovalStatus {
    Pending,
    Resolved(ApprovalResolution),
    Expired,
    Cancelled,
    Terminal,
}

#[derive(Debug, Clone)]
struct ApprovalRecord {
    pending: PendingApproval,
    plan: ToolPlan,
    status: ApprovalStatus,
}

#[derive(Default)]
struct ApprovalState {
    next_revision: u64,
    records: HashMap<String, ApprovalRecord>,
    consumed: HashSet<String>,
    closed_tasks: HashMap<String, ClosedTask>,
}

#[derive(Debug, Clone, Copy)]
enum ClosedTask {
    Cancelled,
    Terminal,
}

#[derive(Default)]
pub struct ApprovalStore {
    state: Mutex<ApprovalState>,
}

impl ApprovalStore {
    pub fn create(&self, plan: ToolPlan, now: DateTime<Utc>) -> Result<PendingApproval, AppError> {
        plan.verify_integrity()?;
        if !plan.requires_approval() {
            return Err(AppError::new(
                "approval_not_required",
                "This tool plan does not require approval.",
            ));
        }
        let mut state = self.lock()?;
        match state.closed_tasks.get(&plan.task_id) {
            Some(ClosedTask::Cancelled) => return Err(rejection("task_cancelled")),
            Some(ClosedTask::Terminal) => return Err(rejection("task_terminal")),
            None => {}
        }
        expire_records(&mut state, now);
        if state.records.values().any(|record| {
            record.pending.task_id == plan.task_id
                && matches!(record.status, ApprovalStatus::Pending)
        }) {
            return Err(AppError::new(
                "approval_pending",
                "The task already has a pending approval.",
            ));
        }
        state.next_revision = state.next_revision.checked_add(1).ok_or_else(|| {
            AppError::new(
                "approval_revision_exhausted",
                "Approval revisions are exhausted.",
            )
        })?;
        let pending = PendingApproval {
            approval_id: uuid::Uuid::new_v4().to_string(),
            call_id: plan.call_id.clone(),
            task_id: plan.task_id.clone(),
            session_id: plan.session_id.clone(),
            project_id: plan.project_id.clone(),
            runtime: plan.runtime.clone(),
            tool_name: plan.tool_name,
            risk: plan.risk,
            normalized_arguments: plan.normalized_arguments.clone(),
            target_paths: plan.target_paths.clone(),
            plan_digest: plan.plan_digest.clone(),
            revision: state.next_revision,
            expires_at: now + Duration::seconds(APPROVAL_TTL_SECONDS),
        };
        state.records.insert(
            pending.approval_id.clone(),
            ApprovalRecord {
                pending: pending.clone(),
                plan,
                status: ApprovalStatus::Pending,
            },
        );
        Ok(pending)
    }

    pub fn respond(&self, decision: ApprovalDecision, now: DateTime<Utc>) -> Result<(), AppError> {
        let mut state = self.lock()?;
        if state.consumed.contains(&decision.approval_id) {
            return Err(rejection("approval_replayed"));
        }
        let record = state
            .records
            .get_mut(&decision.approval_id)
            .ok_or_else(|| {
                AppError::new("approval_unknown", "The approval request was not found.")
            })?;
        match record.status {
            ApprovalStatus::Resolved(_) => return Err(rejection("approval_replayed")),
            ApprovalStatus::Expired => return Err(rejection("approval_expired")),
            ApprovalStatus::Cancelled => return Err(rejection("task_cancelled")),
            ApprovalStatus::Terminal => return Err(rejection("task_terminal")),
            ApprovalStatus::Pending => {}
        }
        if now >= record.pending.expires_at {
            record.status = ApprovalStatus::Expired;
            return Err(rejection("approval_expired"));
        }
        validate_decision(&record.pending, &decision)?;
        record.status = ApprovalStatus::Resolved(match decision.choice {
            ApprovalChoice::Approve => ApprovalResolution::Approved(record.plan.clone()),
            ApprovalChoice::Deny => ApprovalResolution::Denied(record.plan.clone()),
        });
        Ok(())
    }

    pub fn poll(
        &self,
        approval_id: &str,
        task_id: &str,
        now: DateTime<Utc>,
    ) -> Result<ApprovalPoll, AppError> {
        let mut state = self.lock()?;
        poll_locked(&mut state, approval_id, task_id, now)
    }

    pub fn cancel(&self, task_id: &str) {
        let _ = self.cancel_with_plans(task_id);
    }

    pub(crate) fn cancel_with_plans(&self, task_id: &str) -> Vec<ToolPlan> {
        self.update_task(task_id, ApprovalStatus::Cancelled, ClosedTask::Cancelled)
    }

    pub fn terminate(&self, task_id: &str) {
        let _ = self.update_task(task_id, ApprovalStatus::Terminal, ClosedTask::Terminal);
    }

    fn update_task(
        &self,
        task_id: &str,
        status: ApprovalStatus,
        closed: ClosedTask,
    ) -> Vec<ToolPlan> {
        let mut closed_plans = Vec::new();
        if let Ok(mut state) = self.state.lock() {
            match (state.closed_tasks.get(task_id), closed) {
                (Some(ClosedTask::Terminal), ClosedTask::Cancelled) => {}
                _ => {
                    state.closed_tasks.insert(task_id.into(), closed);
                }
            }
            for record in state.records.values_mut() {
                if record.pending.task_id == task_id
                    && matches!(
                        record.status,
                        ApprovalStatus::Pending | ApprovalStatus::Resolved(_)
                    )
                {
                    closed_plans.push(record.plan.clone());
                    record.status = status.clone();
                }
            }
        }
        closed_plans
    }

    fn lock(&self) -> Result<MutexGuard<'_, ApprovalState>, AppError> {
        self.state
            .lock()
            .map_err(|_| AppError::new("approval_state", "Approval state is unavailable."))
    }
}

fn expire_records(state: &mut ApprovalState, now: DateTime<Utc>) {
    for record in state.records.values_mut() {
        if matches!(
            record.status,
            ApprovalStatus::Pending | ApprovalStatus::Resolved(_)
        ) && now >= record.pending.expires_at
        {
            record.status = ApprovalStatus::Expired;
        }
    }
}

fn poll_locked(
    state: &mut ApprovalState,
    approval_id: &str,
    task_id: &str,
    now: DateTime<Utc>,
) -> Result<ApprovalPoll, AppError> {
    if state.consumed.contains(approval_id) {
        return Err(rejection("approval_replayed"));
    }
    let outcome = {
        let record = state.records.get_mut(approval_id).ok_or_else(|| {
            AppError::new("approval_unknown", "The approval request was not found.")
        })?;
        if record.pending.task_id != task_id {
            return Err(rejection("approval_task_mismatch"));
        }
        if matches!(
            record.status,
            ApprovalStatus::Pending | ApprovalStatus::Resolved(_)
        ) && now >= record.pending.expires_at
        {
            record.status = ApprovalStatus::Expired;
        }
        match &record.status {
            ApprovalStatus::Pending => Ok(ApprovalPoll::Pending(record.pending.clone())),
            ApprovalStatus::Resolved(resolution) => Ok(ApprovalPoll::Resolved(resolution.clone())),
            ApprovalStatus::Expired => Err(rejection("approval_expired")),
            ApprovalStatus::Cancelled => Err(rejection("task_cancelled")),
            ApprovalStatus::Terminal => Err(rejection("task_terminal")),
        }
    }?;
    if matches!(outcome, ApprovalPoll::Resolved(_)) {
        state.records.remove(approval_id);
        state.consumed.insert(approval_id.into());
    }
    Ok(outcome)
}

fn validate_decision(
    pending: &PendingApproval,
    decision: &ApprovalDecision,
) -> Result<(), AppError> {
    for (matches, code) in [
        (
            pending.task_id == decision.task_id,
            "approval_task_mismatch",
        ),
        (
            pending.session_id == decision.session_id,
            "approval_session_mismatch",
        ),
        (
            pending.project_id == decision.project_id,
            "approval_project_mismatch",
        ),
        (
            pending.plan_digest == decision.plan_digest,
            "approval_digest_mismatch",
        ),
        (
            pending.revision == decision.revision,
            "approval_revision_mismatch",
        ),
    ] {
        if !matches {
            return Err(rejection(code));
        }
    }
    Ok(())
}

fn rejection(code: &'static str) -> AppError {
    AppError::new(code, "The approval decision was rejected.")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallDescriptor {
    pub index: usize,
    pub call_id: String,
}

impl CallDescriptor {
    pub fn new(index: usize, call_id: impl Into<String>) -> Self {
        Self {
            index,
            call_id: call_id.into(),
        }
    }
}

#[derive(Debug, Default)]
pub struct ToolBudget {
    rounds_started: usize,
    seen_call_ids: HashSet<String>,
    current_calls: VecDeque<String>,
    in_progress: Option<String>,
    check_claimed: bool,
    cancelled: bool,
}

impl ToolBudget {
    pub fn begin_round(&mut self, calls: &[CallDescriptor]) -> Result<(), AppError> {
        self.ensure_active()?;
        if self.in_progress.is_some() || !self.current_calls.is_empty() {
            return Err(budget_error(
                "tool_round_in_progress",
                "The previous tool round is not complete.",
            ));
        }
        if self.rounds_started >= MAX_TOOL_ROUNDS_PER_TASK {
            return Err(budget_error(
                "tool_round_budget_exhausted",
                "The task exceeded its provider tool-round budget.",
            ));
        }
        if calls.is_empty() || calls.len() > MAX_TOOL_CALLS_PER_RESPONSE {
            return Err(budget_error(
                "tool_response_budget_exhausted",
                "The provider response exceeded its tool-call budget.",
            ));
        }
        let mut ids = HashSet::new();
        let mut indexes = HashSet::new();
        for call in calls {
            if call.call_id.is_empty()
                || !ids.insert(call.call_id.as_str())
                || self.seen_call_ids.contains(&call.call_id)
            {
                return Err(budget_error(
                    "tool_call_duplicate_id",
                    "Tool call identifiers must be unique.",
                ));
            }
            if !indexes.insert(call.index) {
                return Err(budget_error(
                    "tool_call_duplicate_index",
                    "Tool call indexes must be unique.",
                ));
            }
        }
        let mut ordered = calls.to_vec();
        ordered.sort_by_key(|call| call.index);
        if ordered
            .iter()
            .enumerate()
            .any(|(expected, call)| call.index != expected)
        {
            return Err(budget_error(
                "tool_call_index_gap",
                "Tool call indexes must be contiguous from zero.",
            ));
        }
        self.rounds_started += 1;
        for call in ordered {
            self.seen_call_ids.insert(call.call_id.clone());
            self.current_calls.push_back(call.call_id);
        }
        Ok(())
    }

    pub fn begin_call(&mut self, call_id: &str) -> Result<(), AppError> {
        self.ensure_active()?;
        if self.in_progress.is_some() {
            return Err(budget_error(
                "tool_call_in_progress",
                "Tool calls execute sequentially.",
            ));
        }
        if self.current_calls.front().map(String::as_str) != Some(call_id) {
            return Err(budget_error(
                "tool_call_out_of_order",
                "Tool calls must execute in provider order.",
            ));
        }
        self.in_progress = Some(call_id.into());
        Ok(())
    }

    pub fn finish_call(&mut self, call_id: &str) -> Result<(), AppError> {
        self.ensure_active()?;
        if self.in_progress.as_deref() != Some(call_id) {
            return Err(budget_error(
                "tool_call_not_active",
                "The tool call is not active.",
            ));
        }
        self.in_progress = None;
        self.current_calls.pop_front();
        Ok(())
    }

    pub fn finish_round(&self) -> Result<(), AppError> {
        self.ensure_active()?;
        if self.in_progress.is_some() || !self.current_calls.is_empty() {
            return Err(budget_error(
                "tool_round_in_progress",
                "The tool round is not complete.",
            ));
        }
        Ok(())
    }

    pub fn claim_check(&mut self) -> Result<(), AppError> {
        self.ensure_active()?;
        if self.check_claimed {
            return Err(budget_error(
                "tool_check_budget_exhausted",
                "Only one project check may run per task.",
            ));
        }
        self.check_claimed = true;
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.cancelled = true;
        self.current_calls.clear();
        self.in_progress = None;
    }

    fn ensure_active(&self) -> Result<(), AppError> {
        if self.cancelled {
            Err(budget_error("task_cancelled", "The task was cancelled."))
        } else {
            Ok(())
        }
    }
}

fn budget_error(code: &'static str, message: &'static str) -> AppError {
    AppError::new(code, message)
}

#[derive(Debug, Default)]
pub struct WriterLease {
    owners: HashMap<String, String>,
}

impl WriterLease {
    pub fn acquire(&mut self, project_id: &str, task_id: &str) -> Result<(), AppError> {
        match self.owners.get(project_id) {
            Some(owner) if owner != task_id => Err(AppError::new(
                "project_writer_busy",
                "Another task owns the project writer lease.",
            )),
            Some(_) => Ok(()),
            None => {
                self.owners.insert(project_id.into(), task_id.into());
                Ok(())
            }
        }
    }

    pub fn release_task(&mut self, task_id: &str) {
        self.owners.retain(|_, owner| owner != task_id);
    }

    pub fn owner(&self, project_id: &str) -> Option<&str> {
        self.owners.get(project_id).map(String::as_str)
    }
}
