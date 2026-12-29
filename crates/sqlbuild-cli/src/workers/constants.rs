//! Worker supervision limits.

use dagnet_process::ownership::models::RunProcessNames;

/// SQLBuild's worker names. The `Local\\` job prefix keeps other sessions out, and the claim variable keeps a stop away from another claim's process.
pub(super) const WORKER_NAMES: RunProcessNames = RunProcessNames {
    claim_env: "SQLBUILD_WORKER_CLAIM",
    job_prefix: "Local\\sqlbuild-worker-",
    lock_directory: ".sqlbuild/snapshot_files",
};
