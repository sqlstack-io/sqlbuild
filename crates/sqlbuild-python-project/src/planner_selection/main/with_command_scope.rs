//! Run one parsed command with its jobs selectable and, for commands that read them, where its run selectors read past runs.

use std::path::PathBuf;

use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_cli::adhoc::main::reads_past_runs::reads_past_runs;
use sqlbuild_cli::run_selectors::main::past_run_source::past_run_source;
use sqlbuild_cli::run_selectors::models::PastRunSource;
use sqlbuild_recall::settings::models::{RecallSettings, StoreLocation};

use crate::job_settings::main::with_job_scope::with_job_scope;
use crate::planner_selection::_helpers::past_runs::with_past_run_source;
use crate::planner_selection::constants::BUILD_COMMANDS;
use sqlbuild_python_base::records::main::fields::attribute_flag::attribute_flag;
use sqlbuild_python_base::records::main::fields::attribute_text::attribute_text;

/// Run `run` with jobs from `project_dir` on `args`' target (`--to` for a clone), clone jobs refused when the command builds, and past runs from its `--server`, else the local SQLite Recall store `recall` names.
pub fn with_command_scope<T>(
    args: &Bound<'_, PyAny>,
    (project_dir, recall): (PathBuf, &Option<(RecallSettings, PathBuf)>),
    run: impl FnOnce() -> T,
) -> PyResult<T> {
    let selected_target: Option<String> =
        attribute_text(args, "to_target")?.or(attribute_text(args, "target")?);
    let source = command_source(args, (&project_dir, selected_target.clone()), recall)?;
    let builds: bool = attribute_text(args, "command")?
        .is_some_and(|command| BUILD_COMMANDS.contains(&command.as_str()));
    Ok(with_job_scope(
        (project_dir, selected_target, builds),
        || with_past_run_source(source, run),
    ))
}

/// Where `args`' command reads past runs; `None` for a command that selects neither audits nor past runs.
fn command_source(
    args: &Bound<'_, PyAny>,
    (project_dir, selected_target): (&std::path::Path, Option<String>),
    recall: &Option<(RecallSettings, PathBuf)>,
) -> PyResult<Option<PastRunSource>> {
    let text = |name: &str| attribute_text(args, name);
    if !text("command")?.is_some_and(|command| reads_past_runs(&command)) {
        return Ok(None);
    }
    let store = match recall.as_ref().map(|(settings, _)| &settings.store) {
        Some(StoreLocation::Sqlite { path }) => Some(path.clone()),
        _ => None,
    };
    Ok(Some(past_run_source(
        (
            text("login_server")?,
            text("login_ca")?.map(PathBuf::from),
            attribute_flag(args, "allow_http_login")?,
            text("person_location")?,
        ),
        (project_dir, selected_target),
        store,
    )))
}
