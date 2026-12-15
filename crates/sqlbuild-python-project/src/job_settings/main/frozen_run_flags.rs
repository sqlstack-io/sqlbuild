//! The command-line flags of a frozen run's settings.

use std::path::PathBuf;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_cli::argv::main::command_settings_arguments::command_settings_arguments;
use sqlbuild_cli::argv::main::job_run_arguments::job_run_arguments;
use sqlbuild_cli::argv::main::job_settings_arguments::job_settings_arguments;
use sqlbuild_orchestration::runs::main::requests::window_settings::window_settings;
use sqlbuild_orchestration::runs::models::{RunCommand, RunRequest};

use crate::job_settings::_helpers::job_run_settings::job_run_settings;
use crate::job_settings::_helpers::named_job_build_settings::job_run_whole_settings;
use crate::job_settings::models::FrozenRunFlags;

/// A frozen run's settings with its window's cursors, and the flags a worker passes for them; a job's run that pins its job, as a build naming jobs freezes one, passes them as that build does.
pub fn frozen_run_flags(
    frozen: &RunRequest,
    project_dir: &Bound<'_, PyAny>,
) -> PyResult<FrozenRunFlags> {
    let mut settings = window_settings(&frozen.settings, frozen.window.as_ref());
    let published: bool = frozen.job_key.is_some() && !frozen.person_build();
    if published {
        settings = job_run_settings(project_dir, settings)?;
    }
    let job_build: Option<String> = frozen
        .job_key
        .clone()
        .filter(|_| published && frozen.command == RunCommand::Build);
    let flags: Vec<String> = match &job_build {
        Some(job) => job_run_arguments(
            job,
            &job_run_whole_settings(
                project_dir.py(),
                settings.clone(),
                &project_dir.extract::<PathBuf>()?,
            )?,
        ),
        None if frozen.command == RunCommand::Build => job_settings_arguments(&settings),
        None => command_settings_arguments(frozen.command.as_str(), &settings),
    }
    .map_err(PyValueError::new_err)?;
    Ok(FrozenRunFlags {
        settings,
        flags,
        job_build,
    })
}
