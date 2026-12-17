//! Register the rule run functions and classes.

use crate::rules::_helpers::rule::rule_dispatch::evaluate_rules_keywords;
use crate::rules::_helpers::rule::rule_run::finish_rule_run;
use crate::rules::_helpers::rule::rule_run::rules_bulk_cache_path;
use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;

/// Register the rule run functions and classes.
pub fn register_rule_run(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(finish_rule_run, module)?)?;
    module.add_function(wrap_pyfunction!(run_rules, module)?)?;
    module.add_function(wrap_pyfunction!(rules_bulk_cache_path, module)?)?;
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
