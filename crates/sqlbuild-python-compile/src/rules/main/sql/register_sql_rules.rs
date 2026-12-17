//! Register the sql rules functions and classes.

use crate::rules::_helpers::sql::sql_rules::run_planned_sql_rules;
use pyo3::prelude::PyAny;
use pyo3::prelude::{Bound, PyResult};
use sqlbuild_python_base::boundary::models::Request;
use sqlbuild_python_base::python_entry;

/// Run the planned SQL rules on the caller while built-in rules evaluate natively.
#[python_entry("run_planned_sql_rules", request)]
fn run_planned_sql_rules_keywords<'py>(
    _py: pyo3::Python<'py>,
    options: Request<'_, 'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let plan: Bound<'py, PyAny> = options.get("plan")?;
    let graph: Bound<'py, PyAny> = options.get("graph")?;
    let dialect: Bound<'py, PyAny> = options.get("dialect")?;
    let early_lint: Bound<'py, PyAny> = options.get("early_lint")?;
    let discovered_inputs: Bound<'py, PyAny> = options.get("discovered_inputs")?;
    run_planned_sql_rules((&plan, &graph), (&discovered_inputs, &dialect, &early_lint))
}
