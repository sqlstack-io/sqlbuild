//! Read `[job_concurrency_limits]` and each target's job concurrency limit limits from `sqlbuild_project.toml`.

use crate::project::errors::LoadFailure;
use crate::project::models::ConfigPaths;
use dagnet_project::rules::models::JobConcurrencyLimits;

/// Each declared job concurrency limit, and its limit on every target in `[targets]`.
pub fn load_job_concurrency_limits(
    paths: &ConfigPaths,
) -> Result<JobConcurrencyLimits, LoadFailure> {
    crate::project::_helpers::documents::job_concurrency_limits_config(paths)
}
