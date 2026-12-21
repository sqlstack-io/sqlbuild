//! SQL run claims retained by the scheduler until reaping.
use dagnet_cli::workers::models::WorkerExit;
use dagnet_server::launchers::models::{Launchers, Relaunch, WorkerChild};
use sqlbuild_orchestration::runs::models::RunClaim;
use std::time::Instant;
#[derive(Debug)]
pub(super) struct ClaimedWorker {
    pub(super) claim: RunClaim,
    pub(super) child: Option<WorkerChild>,
    pub(super) stopping: Option<(Instant, &'static str)>,
    pub(super) exit: Option<WorkerExit>,
    pub(super) launch_failure: Option<&'static str>,
    /// Supervision resumed after a scheduler restart rather than from this scheduler's launch.
    pub(super) recovered: bool,
    /// The worker was killed because a person forced its cancel, rather than after the grace period.
    pub(super) forced: bool,
    /// The server sent the worker SIGKILL, so a later poll waiting for its exit doesn't record it again.
    pub(super) killed: bool,
    /// The process group a local worker this scheduler started leads, registered with the stop switch until its exit is seen, so a forced stop kills it on every Unix and never a reused group.
    pub(super) group: Option<u32>,
    /// The launch waits for the container API; no container started yet.
    pub(super) relaunch: Option<Relaunch>,
    /// When a launch that had waited for the container API started the worker, from which the worker has two minutes to start the run.
    pub(super) relaunched_at: Option<Instant>,
}

/// Physical ownership survives leadership loss; only the current fence changes durable lifecycle.
#[derive(Debug)]
pub(crate) struct Workers {
    pub(super) configuration: Launchers,
    pub(super) active: Vec<ClaimedWorker>,
    pub(super) control_variable: String,
    pub(super) recovered_epoch: Option<i64>,
    /// Days a local location keeps an older snapshot's file copy, and when this owner last pruned them.
    pub(super) snapshot_files: (u16, Option<std::time::Instant>),
    /// `[server] max_cancel_grace`: the latest a stopping worker is killed, whatever grace its steps report.
    pub(super) max_cancel_grace: std::time::Duration,
}
