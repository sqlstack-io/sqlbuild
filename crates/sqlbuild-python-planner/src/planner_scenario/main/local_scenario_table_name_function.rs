//! `local_scenario_table_name` as a function of `module`.

use crate::planner_scenario::_helpers::relations::local_scenario_table_name;

/// `local_scenario_table_name` as a function of `module`.
pub fn local_scenario_table_name_function<'py>(
    module: &pyo3::Bound<'py, pyo3::types::PyModule>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyCFunction>> {
    pyo3::wrap_pyfunction!(local_scenario_table_name, module)
}
