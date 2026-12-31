//! Discover, read and check every orchestration declaration without importing project Python.

use crate::constants::ORCHESTRATION_DIRECTORY;
use crate::orchestration_files::_helpers::inventory_files::{
    check_top_level, failure, read_python_modules, read_toml_files,
};
use crate::orchestration_files::_helpers::read_job_file::read_job_file;
use crate::orchestration_files::_helpers::references::check_references;
use crate::orchestration_files::constants::{GROUPS_DIRECTORY, JOBS_DIRECTORY};
use crate::orchestration_files::models::{
    JobFile, OrchestrationFailure, OrchestrationInventory, PythonModules,
};
use dagnet_discovery::tree::models::ProjectTree;
use dagnet_project::orchestration_files::main::read_group_file::read_group_file;
use dagnet_project::orchestration_files::models::JobGroupFile;

/// Every job, group, calendar and sensor below `orchestration/`, or the first problem with them.
pub fn orchestration_inventory(
    tree: &ProjectTree,
    python_version: (u8, u8),
) -> Result<OrchestrationInventory, OrchestrationFailure> {
    if !tree.is_dir(ORCHESTRATION_DIRECTORY) {
        return Ok(OrchestrationInventory::default());
    }
    check_top_level(tree)?;
    let jobs: Vec<(String, JobFile)> = read_toml_files(tree, JOBS_DIRECTORY, read_job_file)?;
    let groups: Vec<(String, JobGroupFile)> =
        read_toml_files(tree, GROUPS_DIRECTORY, read_group_file)?;
    let PythonModules {
        calendars,
        sensors,
        modules,
    } = read_python_modules(tree, python_version)?;
    let inventory: OrchestrationInventory = OrchestrationInventory {
        jobs,
        groups,
        calendars,
        sensors,
        modules,
    };
    check_references(&inventory).map_err(|(path, error)| failure(&path, error))?;
    Ok(inventory)
}
