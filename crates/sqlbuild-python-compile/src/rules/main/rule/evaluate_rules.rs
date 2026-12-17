//! Evaluate independent rule phases concurrently, then finalize their combined findings.

use crate::rules::_helpers::rule::rule_dispatch;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// Evaluate independent rule phases concurrently, then finalize their combined findings; `selected_keys` and `early_lint` are `None` for the whole project and no early lint.
#[inline]
pub fn evaluate_rules<'py>(
    (graph, config, project_dir): (Bound<'py, PyAny>, Bound<'py, PyAny>, Bound<'py, PyAny>),
    (discovered_inputs, early_lint): (Bound<'py, PyAny>, Bound<'py, PyAny>),
    (selected_keys, dialect, no_sql_analysis): (Bound<'py, PyAny>, Bound<'py, PyAny>, bool),
) -> PyResult<Bound<'py, PyAny>> {
    rule_dispatch::evaluate_rules(
        (graph, config, project_dir),
        (discovered_inputs, early_lint),
        (selected_keys, dialect, no_sql_analysis),
    )
}
