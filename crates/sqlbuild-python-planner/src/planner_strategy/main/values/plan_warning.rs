//! A model's plan warning record from a strategy warning row.

use crate::planner_strategy::_helpers::values;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_analysis::planner_strategy::models::WarningRow;

/// `PlanWarning(model_name=..., severity=..., message=..., code=...)` of `row`.
pub fn plan_warning<'py>(
    model_name: &Bound<'py, PyAny>,
    row: WarningRow,
) -> PyResult<Bound<'py, PyAny>> {
    values::plan_warning(model_name, row)
}
