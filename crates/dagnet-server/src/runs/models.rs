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
    pub priority: i64,
    pub snapshot_id: Uuid,
    pub group: bool,
    pub run_id: Uuid,
    pub location_id: Uuid,
    pub target: &'a str,
    pub parent_run_id: Option<Uuid>,
    /// Reruns are not subject to the single active job check.
    pub exclusive_job: Option<&'a str>,
    pub pools: &'a BTreeMap<String, PoolSlots>,
    pub write_set: &'a BTreeSet<String>,
}

use chrono::{DateTime, Utc};
#[derive(Clone, Debug, Deserialize)]
pub struct QueueCandidate<R> {
    pub request_json: R,
    pub queued_at: DateTime<Utc>,
}

/// A queued top-level run and the limits it takes when admitted, in queue order.
#[derive(Debug)]
pub struct LimitWaiter {
    pub rank: (std::cmp::Reverse<i64>, DateTime<Utc>, Uuid),
    pub run_id: Uuid,
    pub limits: BTreeSet<String>,
}

use std::cmp::Reverse;
impl<R: crate::runs::types::AdmissionRequest> QueueCandidate<R> {
    pub fn rank(&self) -> (Reverse<i64>, chrono::DateTime<chrono::Utc>, Uuid) {
        (
            Reverse(self.request_json.admission().priority),
            self.queued_at,
            self.request_json.admission().run_id,
        )
    }
}
impl LimitWaiter {
    /// The first of `limits` the waiter shares when it ranks ahead of the candidate.
    pub(crate) fn ahead_on<'a>(
        &self,
        position: (Reverse<i64>, DateTime<Utc>, Uuid),
        limits: &'a BTreeSet<String>,
    ) -> Option<&'a String> {
        if self.run_id == position.2 || self.rank >= position {
            return None;
        }
        limits.iter().find(|limit| self.limits.contains(*limit))
    }
}

/// Constructed after authentication; this authority is never deserialized from a request body.
#[derive(Clone, Copy, Debug)]
pub enum RunAuthority<'a> {
    Scheduler(&'a dagnet_control::scheduler::models::SchedulerLease),
    Worker { run_id: Uuid, claim_id: Uuid },
    Operator(&'a dagnet_auth::credentials::models::AuditContext),
}

use crate::groups::models::RunStatus;
#[derive(Clone, Debug, Deserialize)]
pub struct ChangingRun {
    pub status: RunStatus,
    pub worker_instance: Option<Uuid>,
    pub cancel_requested_at: Option<DateTime<Utc>>,
    pub node_counts_json: BTreeMap<String, i64>,
}

/// The admission rule of a host event, separate from the host's serialized payload.
#[derive(Debug, Clone, Copy)]
pub enum Transition<'a> {
    LaunchFailed,
    Invalid,
    Claimed,
    Starting,
    Progress,
    WorkerLost(Uuid),
    Unresponsive,
    Recovered,
    Cancel { forced: bool, reason: &'a str },
    Finish { requires_worker: bool },
}
#[derive(Debug)]
pub struct RunEvent<'a> {
    pub run_id: Uuid,
    pub event_id: Uuid,
    pub claim_id: Option<Uuid>,
    pub transition: Transition<'a>,
}

/// Terminal outcomes cannot be confused with a request to change an active status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    Success,
    Warn,
    Failed,
    Cancelled,
    /// Only a group sets it, on a member it did not run because a job the member depends on failed.
    Skipped,
    /// Only the server sets it, on a member that ran, failed nothing of its own, and skipped nodes because another member's nodes did not succeed.
    Blocked,
}

impl RunOutcome {
    #[must_use]
    pub const fn succeeded(self) -> bool {
        matches!(self, Self::Success | Self::Warn)
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Warn => "warn",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Skipped => "skipped",
            Self::Blocked => "blocked",
        }
    }
}

/// Fields for the durable state projection, whether replaying or applying a new fact.
#[derive(Debug)]
pub enum Projection<'a> {
    Planned,
    Log {
        node_key: &'a str,
        level: &'a str,
        message: &'a str,
    },
    Progress {
        node_key: &'a str,
        rows_so_far: i64,
    },
    Launched,
    Started,
    Unresponsive,
    Recovered,
    CancelRequested,
    WorkerLost {
        external: &'a str,
        lost: &'a str,
    },
    Finished {
        outcome: RunOutcome,
        reason: &'a str,
        check_blocked: bool,
    },
}

/// A run row the store holds but can't read, such as one whose stored request no longer decodes. Listings name it here rather than leave it out or fail whole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct UnreadableRun {
    pub run_id: Uuid,
    /// When it was queued; a page counts it with its runs when it pages on.
    pub queued_at: DateTime<Utc>,
    /// Why the row couldn't be read.
    pub error: String,
}

#[derive(Debug, Deserialize)]
pub struct FamilyPage<R> {
    pub version: i64,
    pub full: bool,
    pub run_ids: Vec<Uuid>,
    pub runs: Vec<R>,
}

/// Host-specific request content together with its common queue fields.
#[derive(Debug)]
pub struct QueuedRun<'a> {
    pub admission: Admission<'a>,
    pub image_id: Option<&'a str>,
    pub kind: &'static str,
    pub origin: &'static str,
    pub job_key: Option<&'a str>,
    pub root_run_id: Uuid,
    pub trigger_id: Option<Uuid>,
    pub tick_id: Option<Uuid>,
    pub rerun_of_run_id: Option<Uuid>,
    pub requested_by: &'a str,
    pub selection: &'a BTreeSet<String>,
    pub pending: usize,
    pub stored: serde_json::Value,
}

/// A retry derives its execution scope from a terminal run, never from caller selectors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RerunRequest {
    /// A new random (UUID v4) or time-ordered (UUID v7) ID; name-based (v5) IDs are refused as the server derives those.
    pub run_id: Uuid,
    pub source_run_id: Uuid,
    pub from_failure: bool,
    pub reason: String,
    pub priority: i64,
    /// Rerun only these nodes of the source run; each must be in its selection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
}
