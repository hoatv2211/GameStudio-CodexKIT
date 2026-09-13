//! Manual planning records, deliberately separate from executable task sessions.
use crate::state::AppError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PacketStatus {
    Planned,
    InProgress,
    Blocked,
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkPacket {
    pub id: String,
    pub title: String,
    pub acceptance: String,
    pub status: PacketStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Milestone {
    pub id: String,
    pub title: String,
    pub packets: Vec<WorkPacket>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MilestonePlan {
    pub schema_version: u32,
    pub project_id: String,
    pub revision: u64,
    pub milestones: Vec<Milestone>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanRequest {
    pub project_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavePlanRequest {
    pub project_id: String,
    pub expected_revision: u64,
    pub milestones: Vec<Milestone>,
}

pub fn empty(project_id: &str) -> MilestonePlan {
    MilestonePlan {
        schema_version: 1,
        project_id: project_id.into(),
        revision: 0,
        milestones: vec![],
    }
}

pub fn validate(plan: &MilestonePlan) -> Result<(), AppError> {
    fn text(value: &str, max: usize) -> bool {
        !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
    }
    let mut ids = HashSet::new();
    if plan.schema_version != 1
        || !crate::storage::valid_component(&plan.project_id)
        || plan.revision > 9_007_199_254_740_991
        || plan.milestones.len() > 50
    {
        return Err(invalid());
    }
    for milestone in &plan.milestones {
        if !crate::storage::valid_component(&milestone.id)
            || !ids.insert(&milestone.id)
            || !text(&milestone.title, 200)
            || milestone.packets.len() > 50
        {
            return Err(invalid());
        }
        for packet in &milestone.packets {
            if !crate::storage::valid_component(&packet.id)
                || !ids.insert(&packet.id)
                || !text(&packet.title, 200)
                || !text(&packet.acceptance, 2000)
            {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

fn invalid() -> AppError {
    AppError::new(
        "milestone_invalid",
        "Planning records exceed limits or contain invalid fields.",
    )
}
