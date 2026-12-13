//! `sqb janitor --job <name>`: the janitor job's run, with what the command line gives on top.

use std::path::PathBuf;

use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_cli::native_commands::main::effective_target::effective_target;
use sqlbuild_discovery::orchestration_files::models::{
    JobFile, JobWorkFile, OrchestrationInventory,
};
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;

/// A refusal of `--job`, reported as the command's own usage error.
fn refused(py: Python<'_>, message: &str, hint: &str) -> pyo3::PyErr {
    new_error(py, ErrorId::CliUser, message, (None, Some(hint)))
}

/// The target a run of a job declared for `targets` cleans up: the one the command line gives, which must be among them; else the active target when it is, or the job's only target. `None` keeps the active target.
fn job_target(
    py: Python<'_>,
    (name, targets): (&str, &[String]),
    (directory, selected): (&PathBuf, Option<String>),
) -> PyResult<Option<String>> {
    if targets.is_empty() {
        return Ok(selected);
    }
    let listed: String = targets.join(", ");
    if let Some(target) = selected {
        if targets.contains(&target) {
            return Ok(Some(target));
        }
        return Err(refused(
            py,
            &format!("janitor job '{name}' cleans up {listed}, not '{target}'"),
            "Leave out --target, or name one of the job's targets.",
        ));
    }
    let active: Option<String> = effective_target(directory, None)
        .map_err(|error| refused(py, &error, "Name the target with --target."))?;
    if active
        .as_ref()
        .is_some_and(|target| targets.contains(target))
    {
        return Ok(None);
    }
    match targets {
        [only] => Ok(Some(only.clone())),
        _ => Err(refused(
            py,
            &format!("janitor job '{name}' cleans up {listed}"),
            "Choose one with --target.",
        )),
    }
}

/// `request` with the janitor job its `--job` names filled in where the command line is silent: the job's `[janitor]` values, as its run freezes them, and its target. Unchanged without `--job`; a job that is not a janitor job is refused.
pub(crate) fn with_janitor_job<'py>(
    py: Python<'py>,
    request: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let Some(name): Option<String> = native_field(request, "job")?.extract()? else {
        return Ok(request.clone());
    };
    if !native_field(request, "as_target")?.is_none() {
        return Err(refused(
            py,
            "janitor --job runs the job on its own target and cannot be combined with --as",
            "Leave out --as, or preview without --job.",
        ));
    }
    let directory: PathBuf = match native_field(request, "project_dir")?.extract()? {
        Some(directory) => directory,
        None => std::env::current_dir()?,
    };
    let inventory: OrchestrationInventory =
        orchestration_declarations(directory.clone().into_pyobject(py)?.as_any())?;
    let Some(job): Option<&JobFile> = inventory
        .jobs
        .iter()
        .map(|(_, job)| job)
        .find(|job| job.run.name.value == name)
    else {
        return Err(refused(
            py,
            &format!("no job named '{name}' is declared in orchestration/jobs"),
            "Name a job with a [janitor] table.",
        ));
    };
    let JobWorkFile::Janitor(options) = &job.work else {
        let (kind, hint): (&str, String) = match job.work {
            JobWorkFile::Clone { .. } => (
                "clone",
                format!(
                    "`sqb build --select job:{name}` names the `sqb clone` command that runs it."
                ),
            ),
            _ => (
                "build",
                format!("Run it with `sqb build --select job:{name}`."),
            ),
        };
        return Err(refused(
            py,
            &format!("'{name}' is a {kind} job, not a janitor job"),
            &hint,
        ));
    };
    let selected: Option<String> = native_field(request, "selected_target")?.extract()?;
    let target: Option<String> = job_target(py, (&name, &job.run.targets), (&directory, selected))?;
    // Typed values stay as given, so the janitor's own check refuses one out of range.
    let typed = |field: &str| -> PyResult<Option<i64>> { native_field(request, field)?.extract() };
    let retention_days: Option<i64> =
        typed("retention_days")?.or(options.retention_days.map(i64::from));
    let history_versions: Option<i64> = typed("direct_state_history_versions")?
        .or(options.direct_state_history_versions.map(i64::from));
    let keep_in_use: bool = native_field(request, "keep_in_use")?.extract::<bool>()?
        || options.keep_in_use == Some(true);
    replaced(
        request,
        &[
            (
                "retention_days",
                retention_days.into_pyobject(py)?.into_any(),
            ),
            (
                "direct_state_history_versions",
                history_versions.into_pyobject(py)?.into_any(),
            ),
            (
                "keep_in_use",
                keep_in_use.into_pyobject(py)?.to_owned().into_any(),
            ),
            ("selected_target", target.into_pyobject(py)?.into_any()),
        ],
    )
}
