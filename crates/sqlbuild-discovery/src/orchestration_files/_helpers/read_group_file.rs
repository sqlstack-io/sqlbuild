//! Read one job group file.

use std::collections::BTreeSet;

use crate::orchestration_files::_helpers::dependencies::group_dependencies;
use crate::orchestration_files::_helpers::raw::{RawJobGroup, RawRun};
use crate::orchestration_files::_helpers::reading::{
    check_keys, error_at, nonblank, run_file, toml_error,
};
use crate::orchestration_files::constants::GROUP_KEYS;
use crate::orchestration_files::errors::FileError;
use crate::orchestration_files::models::{JobGroupFile, Positioned};

/// The job group `text` declares, or the first problem with it and where it is.
pub(crate) fn read_group_file(text: &str) -> Result<JobGroupFile, FileError> {
    check_keys(text, &GROUP_KEYS, "job group")?;
    let run: RawRun = toml::from_str(text).map_err(|error| toml_error(text, &error))?;
    let raw: RawJobGroup = toml::from_str(text).map_err(|error| toml_error(text, &error))?;
    if raw.jobs.is_empty() {
        return Err(error_at(
            text,
            run.name.span().start,
            "a job group needs at least one job in `jobs`".to_owned(),
        ));
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut jobs: Vec<Positioned<String>> = Vec::new();
    for job in raw.jobs {
        let job: Positioned<String> = nonblank(text, job, "job name")?;
        if !seen.insert(job.value.clone()) {
            return Err(FileError {
                message: format!("job '{}' is listed twice", job.value),
                position: job.position,
                help: None,
            });
        }
        jobs.push(job);
    }
    let members: BTreeSet<String> = seen;
    let pin_version: bool = raw.pin_version;
    Ok(JobGroupFile {
        run: run_file(text, run)?,
        jobs,
        dependencies: group_dependencies(text, &members)?,
        pin_version,
    })
}
