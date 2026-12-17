//! Register the sql rules functions and classes.

use crate::rules::_helpers::sql::sql_rules::run_planned_sql_rules;
use pyo3::prelude::PyAny;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::types::PyDict;
use pyo3::{pyfunction, wrap_pyfunction};
use sqlbuild_python_base::boundary::models::Request;

/// Run the planned SQL rules on the caller while built-in rules evaluate natively.
#[pyfunction]
#[pyo3(name = "run_planned_sql_rules", signature = (**options))]
fn run_planned_sql_rules_keywords<'py>(
    options: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let options = Request::new("run_planned_sql_rules", options)?;
    let plan: Bound<'py, PyAny> = options.get("plan")?;
    let graph: Bound<'py, PyAny> = options.get("graph")?;
    let dialect: Bound<'py, PyAny> = options.get("dialect")?;
    let early_lint: Bound<'py, PyAny> = options.get("early_lint")?;
    let discovered_inputs: Bound<'py, PyAny> = options.get("discovered_inputs")?;
    run_planned_sql_rules((&plan, &graph), (&discovered_inputs, &dialect, &early_lint))
}

/// Register the sql rules functions and classes.
pub fn register_sql_rules(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_planned_sql_rules_keywords, module)?)?;
    Ok(())
}
