//! Worker supervision limits.

use dagnet_process::ownership::models::RunProcessNames;

/// SQLBuild's worker names. The `Local\\` job prefix keeps other sessions out, and the claim variable keeps a stop away from another claim's process.
pub(super) const WORKER_NAMES: RunProcessNames = RunProcessNames {
    claim_env: "SQLBUILD_WORKER_CLAIM",
    job_prefix: "Local\\sqlbuild-worker-",
    lock_directory: ".sqlbuild/workers",
};

/// The name prefix and label namespace of SQLBuild's worker containers, which cleanup matches: `sqlbuild-<location>-<run>`, labelled `io.sqlbuild.claim-id`, `.location-id` and `.run-id`.
pub(crate) const DOCKER_IDENTITY: (&str, &str) = ("sqlbuild", "io.sqlbuild");
/// The label holding a worker container's claim, in `DOCKER_IDENTITY`'s namespace.
pub(crate) const CLAIM_LABEL: &str = "io.sqlbuild.claim-id";
