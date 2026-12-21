/// A run's cancel request: the stored actor, the person's display name when a person asked, and the reason given.
#[derive(Debug)]
pub struct Cancellation {
    pub actor: String,
    pub name: Option<String>,
    pub reason: String,
    /// Whether a person forced the cancel; the actor and reason are then the force's.
    pub forced: bool,
}

impl Cancellation {
    /// `cancelled by <name, else actor>: <reason>`, `cancelled (forced) by …` once forced.
    pub fn by(&self) -> String {
        format!(
            "cancelled{} by {}: {}",
            if self.forced { " (forced)" } else { "" },
            self.name.as_deref().unwrap_or(&self.actor),
            self.reason
        )
    }
}

use crate::declarations::models::PoolSlots;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;
/// A node a claimed run waits for and the run holding it, unnamed when that run is in another location or target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NodeWait {
    pub node_key: String,
    pub run_id: Option<Uuid>,
    /// The holding run's job, in a run listing; absent for a run of no job, a holder that isn't named, and in the run's log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_key: Option<String>,
}

/// Scheduling fields borrowed from a fully decoded host request.
#[derive(Debug)]
pub struct Admission<'a> {
    pub run_id: Uuid,
    pub location_id: Uuid,
    pub target: &'a str,
    pub parent_run_id: Option<Uuid>,
    /// Reruns are not subject to the single active job check.
    pub exclusive_job: Option<&'a str>,
    pub pools: &'a BTreeMap<String, PoolSlots>,
    pub write_set: &'a BTreeSet<String>,
}
