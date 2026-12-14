//! The settings each job a command names gives it where its own flags are silent.

use pyo3::prelude::{Bound, PyResult, Python};
use pyo3::types::PyDict;

use crate::job_settings::_helpers::argv::job_scope;
use crate::job_settings::_helpers::named_job_build_settings::each_named_job_settings;
use crate::job_settings::types::CommandJobSettings;

/// The command `argv`, parsed as `namespace`, runs, with each job it names, a group's jobs included, and the settings `argv` leaves to that job; `None` when its command takes no job settings or it can't name a job. Jobs that conflict with each other are refused (`S027`), as settings a past run would give can't settle them.
pub fn command_job_settings(
    py: Python<'_>,
    argv: &[String],
    namespace: &Bound<'_, PyDict>,
) -> PyResult<Option<CommandJobSettings>> {
    let (given, scope) = job_scope(argv, namespace)?;
    let Some((command, selectors, directory, target)) = scope else {
        return Ok(None);
    };
    let jobs = each_named_job_settings(py, (&selectors, &given), (&directory, target))?;
    Ok(Some((command, jobs)))
}
