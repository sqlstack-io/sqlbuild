//! The janitor's effective retention, shared by the janitor command and the published janitor settings.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_analysis::janitor_planning::main::resolve_retention_days::resolve_retention_days;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Retention days and state-history versions: each requested value, else the project's `[janitor]` setting with its defaults.
pub(crate) fn janitor_retention(
    (retention_days, history_versions): (Option<i64>, Option<i64>),
    janitor: &Bound<'_, PyAny>,
) -> PyResult<(i64, i64)> {
    let history_versions = match history_versions {
        Some(versions) => versions,
        None => native_field(janitor, "direct_state_history_versions")?.extract()?,
    };
    Ok((
        resolve_retention_days(
            retention_days,
            native_field(janitor, "retention_days")?.extract()?,
        ),
        history_versions,
    ))
}
