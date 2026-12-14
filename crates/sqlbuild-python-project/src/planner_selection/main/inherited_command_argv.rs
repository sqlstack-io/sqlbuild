//! A local command that selects from a past run runs with that run's recorded settings under its own flags.

use std::path::PathBuf;

use pyo3::exceptions::PyOSError;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyDict;
use sqlbuild_cli::run_selectors::main::inherited_argv::inherited_argv;
use sqlbuild_cli::run_selectors::main::inherited_job_conflict::inherited_job_conflict;
use sqlbuild_cli::run_selectors::main::inherited_settings::inherited_settings;
use sqlbuild_cli::run_selectors::main::past_run_source::past_run_source;
use sqlbuild_python_base::records::main::fields::attribute_text::attribute_text;
use sqlbuild_recall::settings::main::resolve_recall_settings::resolve_recall_settings;
use sqlbuild_recall::settings::models::{SettingsRequest, StoreLocation, StorePurpose};

use crate::job_settings::models::CommandJobs;
use crate::planner_selection::constants::RUN_SELECTOR_COMMANDS;

/// `argv`, parsed as `args` with attributes `namespace`, with the settings of the past run it selects from: from its `--server`, else the local SQLite Recall store. `None` when it selects from no past run or passes `--no-inherit`; the refusal to report when that run can't be read, recorded no settings, or set something differently from a job the command names.
pub fn inherited_command_argv(
    args: &Bound<'_, PyAny>,
    argv: &[String],
    namespace: &Bound<'_, PyDict>,
) -> PyResult<Result<Option<Vec<String>>, String>> {
    let text = |name: &str| attribute_text(args, name);
    if !text("command")?.is_some_and(|command| RUN_SELECTOR_COMMANDS.contains(&command.as_str())) {
        return Ok(Ok(None));
    }
    let project_dir: PathBuf = match text("project_dir")? {
        Some(directory) => PathBuf::from(directory),
        None => std::env::current_dir().map_err(|error| PyOSError::new_err(error.to_string()))?,
    };
    let project_dir: PathBuf = std::fs::canonicalize(&project_dir).unwrap_or(project_dir);
    let selected_target: Option<String> = text("to_target")?.or(text("target")?);
    let server = (
        text("login_server")?,
        text("login_ca")?.map(PathBuf::from),
        text("person_location")?,
    );
    let source = || {
        let request = SettingsRequest {
            project_dir: project_dir.clone(),
            selected_target: selected_target.clone(),
            purpose: StorePurpose::Record,
        };
        let store = match resolve_recall_settings(&request).map(|settings| settings.store) {
            Ok(StoreLocation::Sqlite { path }) => Some(path),
            _ => None,
        };
        past_run_source(server, (&project_dir, selected_target.clone()), store)
    };
    let (inherited, run) = match inherited_argv(argv, source) {
        Ok(Some(inherited)) => inherited,
        Ok(None) => return Ok(Ok(None)),
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Some(named) = CommandJobs::named(args.py(), argv, namespace)? {
        let conflict = inherited_settings(argv, &run).and_then(|settings| {
            inherited_job_conflict((&named.command, &run.run_id), &settings, &named.jobs)
        });
        if let Err(refusal) = conflict {
            return Ok(Err(refusal));
        }
    }
    Ok(Ok(Some(inherited)))
}
