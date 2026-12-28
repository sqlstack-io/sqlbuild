//! A local command that selects from a past run runs with that run's recorded settings under its own flags.

use std::path::PathBuf;

use pyo3::exceptions::PyOSError;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_cli::adhoc::main::reads_past_runs::reads_past_runs;
use sqlbuild_cli::run_selectors::main::inherited_argv::inherited_argv;
use sqlbuild_cli::run_selectors::main::past_run_source::past_run_source;
use sqlbuild_python_base::records::main::fields::attribute_flag::attribute_flag;
use sqlbuild_python_base::records::main::fields::attribute_text::attribute_text;
use sqlbuild_recall::settings::main::resolve_recall_settings::resolve_recall_settings;
use sqlbuild_recall::settings::models::{SettingsRequest, StoreLocation, StorePurpose};

/// `argv`, parsed as `args`, with the settings of the past run it selects from: from its `--server`, else the local SQLite Recall store. `None` when it selects from no past run or passes `--no-inherit`; the refusal to report when that run can't be read or recorded no settings.
pub fn inherited_command_argv(
    args: &Bound<'_, PyAny>,
    argv: &[String],
) -> PyResult<Result<Option<Vec<String>>, String>> {
    let text = |name: &str| attribute_text(args, name);
    if !text("command")?.is_some_and(|command| reads_past_runs(&command)) {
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
        attribute_flag(args, "allow_http_login")?,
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
    Ok(inherited_argv(argv, source))
}
