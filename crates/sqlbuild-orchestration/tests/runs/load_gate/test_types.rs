//! The sizes of the production-sized group run, the limits it keeps, and what one run of it measured.

use crate::runs::models::SqlRunHost;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::runs::models::{RunChange, RunChangeRequest};
use crate::runs::tests::load_gate_helpers::launch;
use crate::snapshots::models::SnapshotInput;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::liveness::observe_run::observe_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::RunReasonCode;
use dagnet_server::scheduler::models::SchedulerCycle;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// A project of `nodes` models whose job group has `members` jobs, each building its own slice; member `i` waits for member `i - layer_width`, and each of its nodes reads the matching node of that member. `snapshot_files` simulated snapshot_files run them, each node taking `node_work_ms`, against PostgreSQL reached with `latency_us` microseconds of one-way network latency. With `cancel_after_ms`, a person cancels the group that long after requesting it. With `restart_after_ms`, the location's warehouse state table holds `history_builds` builds of every node, mirrored before the group starts, and the location restarts that long after the request and reconciles it, by then with some builds gone and some new.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct LoadScenario {
    pub(crate) nodes: usize,
    pub(crate) members: usize,
    pub(crate) layer_width: usize,
    pub(crate) snapshot_files: usize,
    pub(crate) node_work_ms: u64,
    pub(crate) latency_us: u64,
    pub(crate) cancel_after_ms: Option<u64>,
    pub(crate) history_builds: usize,
    pub(crate) restart_after_ms: Option<u64>,
}

/// What a location's warehouse history sync read and sent: the record hashes the server held, the records it lacked, the ones it removed, and from the location's start to its last removal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LocationSynced {
    pub(crate) held: u64,
    pub(crate) sent: u64,
    pub(crate) removed: u64,
    pub(crate) sync_ms: u64,
}

/// What one run of the scenario measured, reported by the process that ran it alone.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct LoadGateObserved {
    /// The group run's final status, or its last status when it didn't end in time.
    pub(crate) group_status: String,
    pub(crate) members_succeeded: u64,
    pub(crate) nodes_succeeded: u64,
    /// The location's runs that hadn't ended once the group had.
    pub(crate) left_open: u64,
    /// Times the scheduler lost its lease.
    pub(crate) fences: u64,
    /// Control database pool waits that timed out in the scheduler, and `/api/health` answers in which the control database wasn't healthy.
    pub(crate) pool_timeouts: u64,
    pub(crate) control_database_failures: u64,
    /// Runs the scheduler found silent past the heartbeat timeout.
    pub(crate) unresponsive: u64,
    /// What stopped a simulated worker, by run, what fenced the scheduler, and every other error it retried.
    pub(crate) failures: Vec<String>,
    pub(crate) slowest_health_ms: u64,
    pub(crate) health_answers: u64,
    /// From the last member's end to the group's.
    pub(crate) finalised_ms: u64,
    /// From the group's request to its end.
    pub(crate) wall_ms: u64,
    pub(crate) members_cancelled: u64,
    /// Members that started and then ended cancelled, so their own worker stopped them.
    pub(crate) members_stopped_running: u64,
    /// The members' nodes still pending or running once the group had ended.
    pub(crate) nodes_unfinished: u64,
    /// The members launched or running, and still queued, when the person cancelled the group.
    pub(crate) running_at_cancel: u64,
    pub(crate) queued_at_cancel: u64,
    /// From the person's cancel to the group's end.
    pub(crate) cancel_settled_ms: u64,
    /// The restarted location's sync, once it ended without an error.
    pub(crate) location_sync: Option<LocationSynced>,
    /// The location's build records the server mirrors once the group has ended.
    pub(crate) mirrored_builds: u64,
}

/// What the scheduler's loop and the simulated snapshot_files saw, shared with the test.
#[derive(Debug, Default)]
pub(crate) struct LoadTally {
    /// Whether the scheduler held its lease at the end of its last cycle.
    pub(crate) led: bool,
    pub(crate) fences: u64,
    pub(crate) pool_timeouts: u64,
    pub(crate) unresponsive: u64,
    pub(crate) failures: Vec<String>,
    /// When the latest member's worker reported its end.
    pub(crate) last_member_ended: Option<Instant>,
    /// The runs, with their claims, cancelled before their worker started, whose end the launcher reports as the server's does once a worker process exits without one.
    pub(crate) unreported: Vec<(Uuid, Uuid)>,
}

/// What every simulated worker shares: the API, the published project, each job's nodes, and the tally.
#[derive(Clone)]
pub(crate) struct LoadWorkers {
    pub(crate) api_url: String,
    pub(crate) baseline: Arc<SnapshotInput>,
    pub(crate) job_nodes: Arc<BTreeMap<String, Vec<String>>>,
    pub(crate) scenario: LoadScenario,
    /// The runs whose simulated snapshot_files are running.
    pub(crate) active: Arc<Mutex<BTreeSet<Uuid>>>,
    pub(crate) tally: Arc<Mutex<LoadTally>>,
}

/// The scheduler's launcher in the scenario: each poll admits the group's members, then claims them while a simulated worker is free, and starts one for each claim.
pub(crate) struct LoadLauncher {
    pub(crate) location: Uuid,
    /// Who the launcher issues each worker's run-scoped token as.
    pub(crate) context: AuditContext,
    pub(crate) snapshot_files: LoadWorkers,
}

impl LoadWorkers {
    pub(crate) fn active(&self) -> std::sync::MutexGuard<'_, BTreeSet<Uuid>> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl LoadLauncher {
    fn tally(&self) -> std::sync::MutexGuard<'_, LoadTally> {
        self.snapshot_files
            .tally
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl dagnet_server::scheduler::types::RunSandboxWorker for LoadLauncher {
    async fn poll(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        let Some(lease) = lease else {
            return Ok(());
        };
        let scope = (self.location, "development");
        let unreported = self.tally().unreported.clone();
        for run in unreported {
            ended_before_start(store, lease, run).await?;
            self.tally().unreported.retain(|ended| *ended != run);
        }
        advance_groups::<SqlRunHost>(store, lease, (&BTreeMap::new(), scope)).await?;
        // As the server's launcher does: read each active worker's run, then claim, renewing the lease every few seconds throughout.
        let mut renewed = Instant::now();
        let active: Vec<Uuid> = self.snapshot_files.active().iter().copied().collect();
        for run_id in active {
            renewed = renewed_by(store, lease, renewed).await?;
            observe_run::<RunChangeRequest>(store, run_id).await?;
        }
        for _ in 0_u64.. {
            let true = self.snapshot_files.active().len() < self.snapshot_files.scenario.snapshot_files else {
                break;
            };
            renewed = renewed_by(store, lease, renewed).await?;
            let Some(claim) =
                claim_next_run::<SqlRunHost>(store, lease, &BTreeMap::new(), scope).await?
            else {
                break;
            };
            launch((store, lease), &self.context, claim, &self.snapshot_files).await?;
        }
        Ok(())
    }

    async fn shutdown(
        &mut self,
        _store: &ControlStore,
        _lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        Ok(())
    }

    fn cycled(&mut self, cycle: &SchedulerCycle) {
        let mut tally = self.tally();
        let lost = tally.led && !cycle.leader;
        tally.fences += u64::from(lost);
        tally.failures.extend(
            lost.then(|| format!("scheduler lost its lease renewing it: {:?}", cycle.timings)),
        );
        tally.led = cycle.leader;
        tally.unresponsive += cycle.unresponsive as u64;
    }

    fn retrying(&mut self, error: &ControlError) {
        let mut tally = self.tally();
        match error {
            ControlError::Fenced(_) => {
                tally.fences += 1;
                tally.failures.push(format!("scheduler fenced: {error}"));
            }
            ControlError::Database(sqlx_core::Error::PoolTimedOut) => tally.pool_timeouts += 1,
            other => tally.failures.push(format!("scheduler: {other}")),
        }
    }
}

/// End a run cancelled before its worker started, as the server's launcher does when that worker exits.
async fn ended_before_start(
    store: &ControlStore,
    lease: &SchedulerLease,
    (run_id, claim_id): (Uuid, Uuid),
) -> Result<(), ControlError> {
    change_run::<SqlRunHost>(
        store,
        RunAuthority::Scheduler(lease),
        &RunChangeRequest {
            event_id: Uuid::new_v5(&claim_id, b"load-gate-unreported-end"),
            run_id,
            claim_id: Some(claim_id),
            change: RunChange::Finished {
                outcome: RunOutcome::Cancelled,
                reason: "cancelled before its worker started".into(),
                reason_code: Some(RunReasonCode::Cancelled),
                exit_code: Some(1),
                help: None,
            },
        },
    )
    .await
    .map(|_| ())
}

/// `lease` renewed when it was last renewed at `renewed` or more than `RENEW_INTERVAL_SECONDS` ago, and when it was last renewed.
async fn renewed_by(
    store: &ControlStore,
    lease: &SchedulerLease,
    renewed: Instant,
) -> Result<Instant, ControlError> {
    let true = renewed.elapsed() >= Duration::from_secs(RENEW_INTERVAL_SECONDS) else {
        return Ok(renewed);
    };
    renew_lease(store, lease).await?;
    Ok(Instant::now())
}
