//! SQL run claims retained by the scheduler until reaping.
use dagnet_cli::run_processes::models::RunProcessExit;
use dagnet_server::sandbox_workers::models::{Relaunch, RunProcessChild};
use sqlbuild_orchestration::runs::models::RunClaim;
use std::time::Instant;
#[derive(Debug)]
pub(crate) struct ClaimedWorker {
    pub(super) claim: RunClaim,
    pub(super) child: Option<RunProcessChild>,
    pub(super) stopping: Option<(Instant, &'static str)>,
    pub(super) exit: Option<RunProcessExit>,
    pub(super) launch_failure: Option<&'static str>,
    /// Why the container API refused the launch, which the run's ending names.
    pub(super) launch_refusal: Option<String>,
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
