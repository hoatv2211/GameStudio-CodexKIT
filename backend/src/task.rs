use crate::model::{TaskEvent, TaskEventKind, TaskStatus};
use chrono::Utc;
use std::collections::HashMap;

pub fn can_transition(from: TaskStatus, to: TaskStatus) -> bool {
    matches!(
        (from, to),
        (TaskStatus::Idle, TaskStatus::Queued)
            | (TaskStatus::Queued, TaskStatus::Running)
            | (TaskStatus::Running, TaskStatus::WaitingInput)
            | (TaskStatus::Running, TaskStatus::WaitingApproval)
            | (TaskStatus::Running, TaskStatus::Completed)
            | (TaskStatus::Running, TaskStatus::Failed)
            | (TaskStatus::Running, TaskStatus::Cancelled)
            | (TaskStatus::WaitingInput, TaskStatus::Running)
            | (TaskStatus::WaitingInput, TaskStatus::Cancelled)
            | (TaskStatus::WaitingApproval, TaskStatus::Running)
            | (TaskStatus::WaitingApproval, TaskStatus::Cancelled)
    )
}

#[derive(Debug, Clone)]
pub struct TaskRecord {
    pub task_id: String,
    pub session_id: String,
    pub runtime: String,
    pub status: TaskStatus,
    pub sequence: u64,
}

#[derive(Debug, Default)]
pub struct TaskController {
    tasks: HashMap<String, TaskRecord>,
}

impl TaskController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        task_id: impl Into<String>,
        session_id: impl Into<String>,
        runtime: impl Into<String>,
    ) {
        let task_id = task_id.into();
        self.tasks.insert(
            task_id.clone(),
            TaskRecord {
                task_id,
                session_id: session_id.into(),
                runtime: runtime.into(),
                status: TaskStatus::Idle,
                sequence: 0,
            },
        );
    }

    pub fn register_task(
        &mut self,
        task_id: impl Into<String>,
        session_id: impl Into<String>,
        runtime: impl Into<String>,
    ) {
        self.register(task_id, session_id, runtime);
    }

    pub fn task(&self, task_id: &str) -> Option<&TaskRecord> {
        self.tasks.get(task_id)
    }

    pub fn transition(
        &mut self,
        status: TaskStatus,
        event_kind: TaskEventKind,
    ) -> Result<TaskEvent, String> {
        if self.tasks.len() != 1 {
            return Err(if self.tasks.is_empty() {
                "no registered task".into()
            } else {
                "transition requires exactly one registered task; use transition_for_task".into()
            });
        }
        let task_id = self.tasks.keys().next().cloned().expect("one task");
        self.transition_for_task(&task_id, status, event_kind)
    }

    pub fn transition_for_task(
        &mut self,
        task_id: &str,
        status: TaskStatus,
        event_kind: TaskEventKind,
    ) -> Result<TaskEvent, String> {
        let record = self
            .tasks
            .get_mut(task_id)
            .ok_or_else(|| "unknown task id".to_string())?;
        if record.status.is_terminal() || !can_transition(record.status.clone(), status.clone()) {
            return Err(format!(
                "invalid transition from {:?} to {:?}",
                record.status, status
            ));
        }
        record.sequence = record
            .sequence
            .checked_add(1)
            .ok_or_else(|| "event sequence overflow".to_string())?;
        record.status = status;
        Ok(TaskEvent::new(
            record.task_id.clone(),
            record.session_id.clone(),
            record.sequence,
            Utc::now().to_rfc3339(),
            record.runtime.clone(),
            event_kind,
        ))
    }

    pub fn accept_event(&mut self, event: &TaskEvent, status: TaskStatus) -> Result<(), String> {
        event.validate().map_err(str::to_string)?;
        let record = self
            .tasks
            .get_mut(&event.task_id)
            .ok_or_else(|| "unknown task id".to_string())?;
        if record.status.is_terminal() {
            return Err("terminal task cannot accept further events".into());
        }
        if event.session_id != record.session_id || event.sequence <= record.sequence {
            return Err("stale task event".into());
        }
        if !can_transition(record.status.clone(), status.clone()) && record.status != status {
            return Err("invalid task transition".into());
        }
        record.sequence = event.sequence;
        record.status = status;
        Ok(())
    }
}
