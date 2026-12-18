//! Installation launch configuration and the physical children retained until reaping.

use std::collections::BTreeMap;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::PathBuf;
use std::time::Instant;

use sqlbuild_orchestration::declarations::models::MemorySize;
use sqlbuild_orchestration::runs::models::RunClaim;
use tokio::process::Child;
use uuid::Uuid;

/// Physical ownership and stop evidence are independent of the scheduler's durable run state.
#[derive(Debug)]
pub(super) enum WorkerChild {
    Local(Child),
    RecoveredLocal(sqlbuild_process_ownership::ownership::models::RecoveredOwnership),
    Docker(DockerWorker),
}

/// A local worker command with the claim ownership it must hold before running any code.
#[derive(Debug)]
pub(super) struct LocalSpawn {
    pub(super) command: tokio::process::Command,
    pub(super) ownership: sqlbuild_process_ownership::ownership::models::PendingOwnership,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum WorkerExit {
    Code(i64),
    Absent,
}

/// The `[launchers]` section of `server.toml`.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Launchers {
    #[serde(default)]
    pub(super) local: Vec<LocalLauncher>,
    #[serde(default)]
    pub(super) docker: Vec<DockerLauncher>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LauncherScope<'a> {
    pub(super) location_id: Uuid,
    pub(super) target: &'a str,
    pub(super) server_url: &'a str,
    pub(super) max_workers: NonZeroUsize,
    pub(super) pool_caps: &'a BTreeMap<String, NonZeroU32>,
}

/// No executable, project path or API address is supplied by an untrusted run request.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalLauncher {
    /// The location's name; start-up resolves it to `location_id`.
    pub(super) location: String,
    #[serde(skip)]
    pub(super) location_id: Uuid,
    pub(super) target: String,
    pub(super) server_url: String,
    pub(super) max_workers: NonZeroUsize,
    pub(super) project_dir: PathBuf,
    pub(super) executable: PathBuf,
    /// Lowers a project's pool limits for this location and target; never raises them.
    #[serde(default)]
    pub(super) pool_caps: BTreeMap<String, NonZeroU32>,
    /// What `sqb dev` hands each worker about the files it writes inside the project.
    #[serde(skip)]
    pub(super) written: Vec<(&'static str, PathBuf)>,
}

/// The installation chooses the daemon and location container; the snapshot pins the worker image.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DockerLauncher {
    /// The location's name; start-up resolves it to `location_id`.
    pub(super) location: String,
    #[serde(skip)]
    pub(super) location_id: Uuid,
    pub(super) target: String,
    pub(super) server_url: String,
    pub(super) max_workers: NonZeroUsize,
    pub(super) socket: PathBuf,
    pub(super) location_container: String,
    pub(super) executable: String,
    #[serde(default)]
    pub(super) run: RunDefaults,
    /// Lowers a project's pool limits for this location and target; never raises them.
    #[serde(default)]
    pub(super) pool_caps: BTreeMap<String, NonZeroU32>,
    #[serde(default)]
    pub(super) launch_retry: LaunchRetry,
}

/// How a run launches again while the container API doesn't answer, with `RetryPolicy`'s fields: `max_attempts` counts the first launch, and a launch that would start after `max_elapsed_seconds` from the first failure fails the run instead.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct LaunchRetry {
    pub(super) max_attempts: u32,
    pub(super) initial_delay_seconds: f64,
    pub(super) backoff_multiplier: f64,
    pub(super) max_delay_seconds: f64,
    pub(super) max_elapsed_seconds: f64,
    pub(super) jitter: bool,
}

impl Default for LaunchRetry {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            initial_delay_seconds: 5.0,
            backoff_multiplier: 2.0,
            max_delay_seconds: 60.0,
            max_elapsed_seconds: 180.0,
            jitter: true,
        }
    }
}

/// Why a Docker worker didn't start: the container API didn't answer and may on a later attempt, or anything else.
#[derive(Debug)]
pub(super) enum LaunchFailure {
    Unavailable(String),
    Failed(sqlbuild_orchestration::store::errors::ControlError),
}

/// A claimed run whose launch waits for the container API or starts again after an interrupted one: which of the run's launches it is, its failed attempts so far, when the first failed, when the next starts, the run's credential and the last API error.
#[derive(Debug)]
pub(super) struct Relaunch {
    pub(super) launch: u32,
    pub(super) failed_attempts: u32,
    pub(super) first_failed: Instant,
    pub(super) next_at: Instant,
    pub(super) bearer: String,
    pub(super) reason: String,
}

/// Worker container limits for every run of a launcher; a job's `resources` override them up to `max_memory`.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RunDefaults {
    pub(super) memory: Option<MemorySize>,
    pub(super) cpus: Option<f64>,
    pub(super) pids: Option<u64>,
    pub(super) cgroup_parent: Option<String>,
    pub(super) max_memory: Option<MemorySize>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Launcher<'a> {
    Local(&'a LocalLauncher),
    Docker(&'a DockerLauncher),
}

/// Retain the deterministic identity before create/start, including uncertain HTTP responses.
#[derive(Debug)]
pub(super) struct DockerWorker {
    pub(super) client: reqwest::Client,
    pub(super) name: String,
    pub(super) claim_id: Uuid,
    pub(super) image_id: String,
}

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
