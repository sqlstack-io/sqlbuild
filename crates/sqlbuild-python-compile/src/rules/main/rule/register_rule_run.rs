//! Register the rule run functions and classes.

use crate::rules::_helpers::rule::rule_dispatch::evaluate_rules_keywords;
use crate::rules::_helpers::rule::rule_run::finish_rule_run;
use crate::rules::_helpers::rule::rule_run::rules_bulk_cache_path;
use pyo3::prelude::{Bound, PyAny, PyModule, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the rule run functions and classes.
pub fn register_rule_run(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(finish_rule_run, module)?,
            wrap_pyfunction!(run_rules, module)?,
            wrap_pyfunction!(rules_bulk_cache_path, module)?,
        ],
    )?;
    Ok(())
}

/// Run the selected built-in, SQL and custom rules; custom rules run on their worker threads.
#[pyfunction]
#[pyo3(signature = (**options))]
fn run_rules<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    evaluate_rules_keywords(py, options)
}
