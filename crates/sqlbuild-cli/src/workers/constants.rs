//! Worker supervision limits.

use dagnet_process::ownership::models::WorkerNames;

/// SQLBuild's worker names. The `Local\\` job prefix keeps other sessions out, and the claim variable keeps a stop away from another claim's process.
pub(super) const WORKER_NAMES: WorkerNames = WorkerNames {
    claim_env: "SQLBUILD_WORKER_CLAIM",
    job_prefix: "Local\\sqlbuild-worker-",
    lock_directory: ".sqlbuild/workers",
};

/// The launches a run gets when each stops before its worker's container starts, as when the scheduler loses its lease or the server stops mid-launch; the run fails once the last is interrupted too.
pub(super) const INTERRUPTED_LAUNCH_LIMIT: u32 = 3;

/// Immutable Docker image identities use the full SHA-256 hexadecimal digest.
pub(super) const IMAGE_ID_HEX_LENGTH: usize = 64;

/// A scheduler cycle longer than this, half the lease, is a real overrun and is logged with its phase timings.
pub(super) const SLOW_SCHEDULER_CYCLE: std::time::Duration = std::time::Duration::from_secs(
    dagnet_control::scheduler::constants::LEASE_TTL_SECONDS.unsigned_abs() / 2,
);

/// How long a local launcher's executable may take to name its version when the server opens.
pub(super) const VERSION_CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// How often a supervisor shutting down re-reads when a stopping worker's Python steps reach the end of their grace.
pub(super) const STOPPING_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
