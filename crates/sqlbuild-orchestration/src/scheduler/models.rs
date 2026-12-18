//! Values owned by the scheduler, independent of Python and runtime timers.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::declarations::models::{JobDefinition, TriggerDefinition, TriggerStatus};

/// A holder must present the exact epoch for every scheduler write.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulerLease {
    pub holder: Uuid,
    pub epoch: i64,
    pub expires_at: DateTime<Utc>,
    /// The address people reach the UI at, carried so changes made under the lease link runs under it.
    #[serde(default)]
    pub origin: Option<String>,
}

impl SchedulerLease {
    /// The fence `step` met holding this lease, after logging how late its renewal came at `now` on the database clock: by the `stored` lease row when it is still this lease, expired; otherwise by the end this server last renewed it to, with whether another holder took it over, the row is gone, or it couldn't be read, which still fences. `last_renewal_ms_ago` is how long ago that renewal was, and `expired_ms_ago` how long the lease had been over.
    pub(crate) fn fenced(
        &self,
        step: dagnet_store::store::models::LeaseStep,
        (stored, now): (
            Result<
                Option<crate::scheduler::types::StoredLease>,
                dagnet_store::store::errors::ControlError,
            >,
            DateTime<Utc>,
        ),
    ) -> dagnet_store::store::errors::ControlError {
        let (state, ends_at): (&str, DateTime<Utc>) = match stored {
            Ok(Some((holder, epoch, ends_at))) if holder == self.holder && epoch == self.epoch => {
                ("expired", ends_at)
            }
            Ok(Some(_)) => ("taken_over", self.expires_at),
            Ok(None) => ("missing", self.expires_at),
            Err(_) => ("unread", self.expires_at),
        };
        let renewed_at: DateTime<Utc> =
            ends_at - chrono::TimeDelta::seconds(crate::scheduler::constants::LEASE_TTL_SECONDS);
        Self::log(&format!(
            "scheduler_fenced step=\"{}\" run_id={} lease={state} last_renewal_ms_ago={} expired_ms_ago={}",
            step.name,
            step.run_id
                .map_or_else(|| "-".to_owned(), |run_id| run_id.to_string()),
            (now - renewed_at).num_milliseconds(),
            (now - ends_at).num_milliseconds(),
        ));
        dagnet_store::store::errors::ControlError::Fenced(Some(step))
    }

    /// Log a renewal of this lease that has waited `waited` and still hasn't finished: how long it has waited, the lease's epoch, what the renewal waits on, and the operation in this process holding the writer lock and for how long, `-` when none does.
    pub(crate) fn log_slow_renewal(
        &self,
        store: &dagnet_store::store::models::ControlStore,
        waited: std::time::Duration,
    ) {
        let waiting_on: &str = match store {
            dagnet_store::store::models::ControlStore::Sqlite(_) => "writer turn",
            dagnet_store::store::models::ControlStore::Postgres(_) => "lease session",
        };
        let (holder, held): (String, String) = match store.writer_holder() {
            Ok(Some((operation, held))) => (operation, held.as_millis().to_string()),
            _ => ("-".to_owned(), "-".to_owned()),
        };
        Self::log(&format!(
            "slow_lease_renewal waited_ms={} epoch={} waiting_on=\"{waiting_on}\" writer_holder=\"{holder}\" writer_held_ms={held}",
            waited.as_millis(),
            self.epoch,
        ));
    }

    /// Write `line`, about the scheduler's lease, to the server log, standard error.
    fn log(line: &str) {
        eprintln!("{line}");
        #[cfg(test)]
        crate::health::tests::helpers::note_server_log(line);
    }
}

/// Process identity survives cycles; the database remains authoritative for leadership.
#[derive(Clone, Debug)]
pub struct SchedulerState {
    pub(crate) holder: Uuid,
    pub(crate) lease: Option<SchedulerLease>,
    pub(crate) pruned_at: Option<std::time::Instant>,
    /// The address people reach the UI at, which sensor events link runs under.
    pub(crate) origin: Option<String>,
    /// The server's health, which each cycle reports to.
    pub(crate) health: Option<crate::health::models::ServerHealth>,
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
    pub fn with_health(self, health: crate::health::models::ServerHealth) -> Self {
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

/// Validated at the native boundary and evaluated as wall-clock times with SQLBuild's DST policy.
#[derive(Clone, Debug)]
pub struct CronSchedule {
    pub(crate) expression: croner::Cron,
    pub(crate) timezone: chrono_tz::Tz,
}

/// The durable cursor and waiting work an evaluation decides from; due times come from the declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TickState {
    pub trigger_id: Uuid,
    pub started_at: DateTime<Utc>,
    pub last_tick_for: Option<DateTime<Utc>>,
    /// Only unclaimed waiting work can cover a later tick; executing work cannot cover future data.
    pub waiting_run: Option<Uuid>,
    /// An active run of the job when its overlap is `skip`; a tick that missed earlier occurrences still queues.
    pub active_run: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum TickDecision {
    Requested { run_id: Uuid },
    Covered { covered_by_run_id: Uuid },
    Skipped { active_run_id: Uuid },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TickAction {
    pub tick_id: Uuid,
    pub scheduled_for: DateTime<Utc>,
    pub decision: TickDecision,
    /// The earlier due times this tick folded into its one decision, after a gap with no scheduler; none when it is on time.
    pub missed: Option<MissedTimes>,
}

/// The due times a catch-up tick covers: how many, its own included, and the first and last of those before its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissedTimes {
    /// At least 2; one more than `MISSED_COUNT_LIMIT` when it covers more than that.
    pub count: i64,
    pub first: DateTime<Utc>,
    pub last: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TickPlan {
    pub actions: Vec<TickAction>,
    pub last_tick_for: Option<DateTime<Utc>>,
    pub next_due_at: Option<DateTime<Utc>>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TickOutcome {
    Requested,
    Covered,
    /// The job's overlap is `skip` and `active_run_id` was still active.
    Skipped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TickRecord {
    pub tick_id: Uuid,
    pub trigger_id: Uuid,
    pub scheduled_for: DateTime<Utc>,
    pub evaluated_at: DateTime<Utc>,
    pub epoch: i64,
    pub outcome: TickOutcome,
    pub run_id: Option<Uuid>,
    pub covered_by_run_id: Option<Uuid>,
    pub active_run_id: Option<Uuid>,
    /// After a gap with no scheduler, how many due times this tick covers, its own included (100,001 above 100,000); null when on time.
    #[serde(default)]
    pub missed_count: Option<i64>,
    /// The first due time it covers before its own; null with `missed_count`.
    #[serde(default)]
    pub first_missed_at: Option<DateTime<Utc>>,
    /// The last due time it covers before its own; null with `missed_count`.
    #[serde(default)]
    pub last_missed_at: Option<DateTime<Utc>>,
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
