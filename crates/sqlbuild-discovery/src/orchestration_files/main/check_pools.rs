//! Refuse a job or job group taking a pool the project does not declare, or more of it than its limit.

use dagnet_project::rules::main::check_pools::check_pools as shared_check_pools;
use dagnet_project::rules::models::PoolLimits;

use crate::orchestration_files::_helpers::inventory_files::failure;
use crate::orchestration_files::models::{OrchestrationFailure, OrchestrationInventory};
use dagnet_project::orchestration_files::errors::FileError;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;

/// The first job or job group taking an undeclared pool, or more slots than a target it runs in allows.
pub fn check_pools(
    inventory: &OrchestrationInventory,
    limits: &PoolLimits,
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
        if let Err(problem) = shared_check_pools(
            (kind, &run.name.value),
            &run.targets,
            &run.pools,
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
