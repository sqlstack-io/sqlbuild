//! Values the scheduler owns: its lease, schedules and the ticks it decides.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Schedule {
    Cron {
        expression: String,
        timezone: String,
    },
    Calendar {
        times: BTreeSet<DateTime<Utc>>,
        refresh_at: DateTime<Utc>,
    },
}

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
        host: dagnet_store::store::models::StoreHost,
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
        (host.log_line)(&format!(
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
        (store.host().log_line)(&format!(
            "slow_lease_renewal waited_ms={} epoch={} waiting_on=\"{waiting_on}\" writer_holder=\"{holder}\" writer_held_ms={held}",
            waited.as_millis(),
            self.epoch,
        ));
    }
}

/// Validated at the native boundary and evaluated as wall-clock times with the scheduler's DST policy.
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

/// The scheduler step a task is in, since when, and the lease it holds, if any; a watchdog renews that lease while the step makes progress.
#[derive(Clone, Debug)]
pub struct SchedulerProgress {
    /// What the step does, as a phrase after "while", such as "advancing a job group run".
    pub step: &'static str,
    pub since: tokio::time::Instant,
    pub lease: Option<SchedulerLease>,
}

impl SchedulerProgress {
    /// Entering `step` now, holding `lease`.
    #[must_use]
    pub fn new(step: &'static str, lease: Option<&SchedulerLease>) -> Self {
        Self {
            step,
            since: tokio::time::Instant::now(),
            lease: lease.cloned(),
        }
    }
}
