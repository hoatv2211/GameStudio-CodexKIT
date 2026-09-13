//! Versioned scheduled-task records and deterministic cadence validation.

use crate::state::AppError;
use chrono::{DateTime, Datelike, Days, FixedOffset, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const SCHEDULE_SCHEMA_VERSION: u32 = 1;
pub const MAX_SCHEDULES: usize = 200;
pub const MAX_SCHEDULE_TITLE_CHARS: usize = 200;
pub const MAX_SCHEDULE_PROMPT_BYTES: usize = 32 * 1024;
pub const MAX_PROMPT_SUMMARY_CHARS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ScheduleCadence {
    Once {
        run_at: String,
    },
    Daily {
        hour: u8,
        minute: u8,
        utc_offset_minutes: i16,
    },
    Weekly {
        weekdays: Vec<u8>,
        hour: u8,
        minute: u8,
        utc_offset_minutes: i16,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ScheduleScope {
    Workspace,
    Project { project_id: String },
    Session { session_id: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ScheduledTaskStatus {
    Active,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ScheduledTaskRecord {
    pub id: String,
    pub title: String,
    pub prompt: String,
    pub cadence: ScheduleCadence,
    pub enabled: bool,
    pub scope: ScheduleScope,
    pub runtime: String,
    pub status: ScheduledTaskStatus,
    pub revision: u64,
    pub next_run_at: Option<String>,
    pub last_run_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ScheduledTaskIndex {
    pub schema_version: u32,
    pub tasks: Vec<ScheduledTaskRecord>,
}

impl Default for ScheduledTaskIndex {
    fn default() -> Self {
        Self {
            schema_version: SCHEDULE_SCHEMA_VERSION,
            tasks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledTaskView {
    pub id: String,
    pub title: String,
    pub prompt_summary: String,
    pub cadence: ScheduleCadence,
    pub enabled: bool,
    pub scope: ScheduleScope,
    pub runtime: String,
    pub status: ScheduledTaskStatus,
    pub revision: u64,
    pub next_run_at: Option<String>,
    pub last_run_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<&ScheduledTaskRecord> for ScheduledTaskView {
    fn from(record: &ScheduledTaskRecord) -> Self {
        Self {
            id: record.id.clone(),
            title: record.title.clone(),
            prompt_summary: prompt_summary(&record.prompt),
            cadence: record.cadence.clone(),
            enabled: record.enabled,
            scope: record.scope.clone(),
            runtime: record.runtime.clone(),
            status: record.status.clone(),
            revision: record.revision,
            next_run_at: record.next_run_at.clone(),
            last_run_at: record.last_run_at.clone(),
            created_at: record.created_at.clone(),
            updated_at: record.updated_at.clone(),
        }
    }
}

pub(crate) fn valid_identifier(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok()
}

pub(crate) fn valid_runtime(value: &str) -> bool {
    matches!(value, "codex-cli" | "openai-compatible" | "hermes")
}

pub(crate) fn valid_title(value: &str) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= MAX_SCHEDULE_TITLE_CHARS
        && !value.chars().any(char::is_control)
}

pub(crate) fn valid_prompt(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= MAX_SCHEDULE_PROMPT_BYTES
        && !value.chars().any(|character| {
            character.is_control() && character != '\n' && character != '\r' && character != '\t'
        })
}

pub(crate) fn parse_timestamp(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|value| value.with_timezone(&Utc))
}

impl ScheduleCadence {
    pub(crate) fn validate(&self) -> bool {
        match self {
            Self::Once { run_at } => parse_timestamp(run_at).is_some(),
            Self::Daily {
                hour,
                minute,
                utc_offset_minutes,
            } => *hour <= 23 && *minute <= 59 && (-720..=840).contains(utc_offset_minutes),
            Self::Weekly {
                weekdays,
                hour,
                minute,
                utc_offset_minutes,
            } => {
                !weekdays.is_empty()
                    && weekdays.len() <= 7
                    && weekdays.iter().all(|day| (1..=7).contains(day))
                    && weekdays.iter().copied().collect::<HashSet<_>>().len() == weekdays.len()
                    && *hour <= 23
                    && *minute <= 59
                    && (-720..=840).contains(utc_offset_minutes)
            }
        }
    }

    pub(crate) fn next_after(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        if !self.validate() {
            return None;
        }
        match self {
            Self::Once { run_at } => parse_timestamp(run_at).filter(|run| *run > now),
            Self::Daily {
                hour,
                minute,
                utc_offset_minutes,
            } => next_fixed_offset(now, *hour, *minute, *utc_offset_minutes, None),
            Self::Weekly {
                weekdays,
                hour,
                minute,
                utc_offset_minutes,
            } => next_fixed_offset(now, *hour, *minute, *utc_offset_minutes, Some(weekdays)),
        }
    }
}

fn next_fixed_offset(
    now: DateTime<Utc>,
    hour: u8,
    minute: u8,
    utc_offset_minutes: i16,
    weekdays: Option<&Vec<u8>>,
) -> Option<DateTime<Utc>> {
    let offset = FixedOffset::east_opt(i32::from(utc_offset_minutes) * 60)?;
    let local_now = now.with_timezone(&offset);
    for day_offset in 0..=7 {
        let date = local_now
            .date_naive()
            .checked_add_days(Days::new(day_offset))?;
        if weekdays.is_some_and(|days| !days.contains(&(date.weekday().number_from_monday() as u8)))
        {
            continue;
        }
        let naive = date.and_hms_opt(u32::from(hour), u32::from(minute), 0)?;
        let candidate = offset
            .from_local_datetime(&naive)
            .single()?
            .with_timezone(&Utc);
        if candidate > now {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn prompt_summary(prompt: &str) -> String {
    let normalized = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.chars().count() <= MAX_PROMPT_SUMMARY_CHARS {
        return normalized;
    }
    let mut summary: String = normalized
        .chars()
        .take(MAX_PROMPT_SUMMARY_CHARS.saturating_sub(1))
        .collect();
    summary.push('…');
    summary
}

pub(crate) fn validate_index(index: &ScheduledTaskIndex) -> Result<(), AppError> {
    if index.schema_version != SCHEDULE_SCHEMA_VERSION {
        return Err(AppError::new(
            "state_version",
            "Scheduled task state uses an unsupported schema version.",
        ));
    }
    if index.tasks.len() > MAX_SCHEDULES {
        return Err(AppError::new(
            "state_bounds",
            "Scheduled task state exceeds safety limits.",
        ));
    }
    let mut ids = HashSet::new();
    for record in &index.tasks {
        let timestamps_valid = parse_timestamp(&record.created_at).is_some()
            && parse_timestamp(&record.updated_at).is_some()
            && record
                .next_run_at
                .as_deref()
                .is_none_or(|value| parse_timestamp(value).is_some())
            && record
                .last_run_at
                .as_deref()
                .is_none_or(|value| parse_timestamp(value).is_some());
        let status_valid = match record.status {
            ScheduledTaskStatus::Active => record.enabled && record.next_run_at.is_some(),
            ScheduledTaskStatus::Paused => !record.enabled,
            ScheduledTaskStatus::Cancelled => !record.enabled && record.next_run_at.is_none(),
            ScheduledTaskStatus::Completed | ScheduledTaskStatus::Failed => !record.enabled,
        };
        if !ids.insert(record.id.as_str())
            || !valid_identifier(&record.id)
            || !valid_title(&record.title)
            || !valid_prompt(&record.prompt)
            || !record.cadence.validate()
            || !valid_runtime(&record.runtime)
            || !scope_shape_valid(&record.scope)
            || record.revision == 0
            || !timestamps_valid
            || !status_valid
        {
            return Err(AppError::new(
                "state_corrupt",
                "Scheduled task state is invalid and was left unchanged.",
            ));
        }
    }
    Ok(())
}

fn scope_shape_valid(scope: &ScheduleScope) -> bool {
    match scope {
        ScheduleScope::Workspace => true,
        ScheduleScope::Project { project_id } => valid_identifier(project_id),
        ScheduleScope::Session { session_id } => valid_identifier(session_id),
    }
}

pub(crate) fn schedule_error(code: &'static str, message: &'static str) -> AppError {
    AppError::new(code, message)
}
