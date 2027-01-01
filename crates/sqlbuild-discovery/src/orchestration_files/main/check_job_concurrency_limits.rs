//! Refuse a job or job group taking a job concurrency limit the project does not declare, or more of it than its limit.

use dagnet_project::rules::main::check_job_concurrency_limits::check_job_concurrency_limits as shared_check_job_concurrency_limits;
use dagnet_project::rules::models::JobConcurrencyLimits;

use crate::orchestration_files::_helpers::inventory_files::failure;
use crate::orchestration_files::models::{OrchestrationFailure, OrchestrationInventory};
use dagnet_project::orchestration_files::errors::FileError;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;

/// The first job or job group taking an undeclared job concurrency limit, or more slots than a target it runs in allows.
pub fn check_job_concurrency_limits(
    inventory: &OrchestrationInventory,
    limits: &JobConcurrencyLimits,
) -> Result<(), OrchestrationFailure> {
    let runs = inventory
        .jobs
        .iter()
        .map(|(path, job)| (path, ("job", &job.run)))
        .chain(
            inventory
                .groups
                .iter()
                .map(|(path, group)| (path, ("job group", &group.run))),
        );
    for (path, (kind, run)) in runs {
        if let Err(problem) = shared_check_job_concurrency_limits(
            (kind, &run.name.value),
            &run.targets,
            &run.job_concurrency_limits,
            (limits, PROJECT_CONFIG_FILENAME),
        ) {
            return Err(failure(
                path,
                FileError {
                    message: problem.message,
                    position: run.name.position,
                    help: problem.help,
                },
            ));
        }
    }
    Ok(())
}
