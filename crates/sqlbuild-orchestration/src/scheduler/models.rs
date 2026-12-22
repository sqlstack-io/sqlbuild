//! Values owned by the scheduler, independent of Python and runtime timers.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::declarations::models::{JobDefinition, TriggerDefinition, TriggerStatus};
use dagnet_control::scheduler::models::SchedulerLease;

/// Process identity survives cycles; the database remains authoritative for leadership.
#[derive(Clone, Debug)]
pub struct SchedulerState {
    pub(crate) holder: Uuid,
    pub(crate) lease: Option<SchedulerLease>,
    pub(crate) pruned_at: Option<std::time::Instant>,
    /// The address people reach the UI at, which sensor events link runs under.
    pub(crate) origin: Option<String>,
    /// The server's health, which each cycle reports to.
    pub(crate) health: Option<dagnet_server::health::models::ServerHealth>,
}

impl SchedulerState {
    #[must_use]
    pub const fn new(holder: Uuid) -> Self {
        Self {
            holder,
            lease: None,
            pruned_at: None,
            origin: None,
            health: None,
        }
    }

    /// The state whose cycles report to the server's `health`.
    #[must_use]
    pub fn with_health(self, health: dagnet_server::health::models::ServerHealth) -> Self {
        Self {
            health: Some(health),
            ..self
        }
    }

    /// The state whose sensor events link runs under `origin`, such as `https://sqlbuild.example.com`.
    #[must_use]
    pub fn with_origin(self, origin: Option<String>) -> Self {
        Self { origin, ..self }
    }
}

#[derive(Clone, Debug)]
pub struct SchedulerCycle {
    pub leader: bool,
    pub evaluated: usize,
    pub ticks: usize,
    pub unresponsive: usize,
    pub wait_for: std::time::Duration,
    /// When `wait_for` was read, so the loop wakes on time however long the store takes afterwards.
    pub wait_from: std::time::Instant,
    pub timings: CycleTimings,
}

/// Wall time per cycle phase, which separates a late wake from slow store writes.
#[derive(Clone, Debug)]
pub struct CycleTimings {
    pub started_at: DateTime<Utc>,
    pub lease: std::time::Duration,
    pub triggers: std::time::Duration,
    pub monitor: std::time::Duration,
    pub prune: std::time::Duration,
    pub next_due: std::time::Duration,
}

impl CycleTimings {
    pub fn total(&self) -> std::time::Duration {
        self.lease + self.triggers + self.monitor + self.prune + self.next_due
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct DueTrigger {
    pub(crate) trigger_id: Uuid,
    pub(crate) location_id: Uuid,
    pub(crate) target: String,
    pub(crate) job_key: String,
    pub(crate) snapshot_id: Uuid,
    pub(crate) image_id: Option<String>,
    pub(crate) definition_json: TriggerDefinition,
    pub(crate) job_json: JobDefinition,
    pub(crate) run_kind: crate::runs::models::RunKind,
    pub(crate) started_at: DateTime<Utc>,
    pub(crate) last_tick_for: Option<DateTime<Utc>>,
    pub(crate) status: TriggerStatus,
}

/// Which due triggers a scheduler drain evaluates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DueKind {
    Schedule,
    Sensor,
}

impl DueKind {
    /// The `sqb_triggers.kind` it reads.
    pub(crate) fn stored(self) -> &'static str {
        match self {
            Self::Schedule => "schedule",
            Self::Sensor => "sensor",
        }
    }
}

/// Failures the scheduler has retried in a row: worker launcher requests, fences of one step, and cycles stopped at the control database's statement limit since the last that completed, with since when and how long such a streak may last before health says the scheduler is failing.
#[derive(Clone, Debug)]
pub(crate) struct SchedulerRetries {
    pub(crate) launcher_failures: u32,
    /// The step the latest cycles were fenced in, when a lease check named it.
    pub(crate) fenced_step: Option<dagnet_store::store::models::LeaseStep>,
    /// How many cycles in a row ended fenced in `fenced_step`.
    pub(crate) fences: u32,
    /// The last cycle ended fenced, so the next one, which finds the lease gone, still belongs to the same run of fences.
    pub(crate) rejoining: bool,
    pub(crate) timeouts: u32,
    pub(crate) timed_out_since: Option<tokio::time::Instant>,
    pub(crate) failing_after: std::time::Duration,
}

impl Default for SchedulerRetries {
    fn default() -> Self {
        Self {
            launcher_failures: 0,
            fenced_step: None,
            fences: 0,
            rejoining: false,
            timeouts: 0,
            timed_out_since: None,
            failing_after: crate::scheduler::constants::TIMED_OUT_FAILING_AFTER,
        }
    }
}
