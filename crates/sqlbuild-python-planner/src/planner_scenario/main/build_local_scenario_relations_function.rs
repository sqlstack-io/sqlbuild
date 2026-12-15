//! `build_local_scenario_relations` as a function of `module`.

use crate::planner_scenario::_helpers::relations::build_local_scenario_relations;

/// `build_local_scenario_relations` as a function of `module`.
pub fn build_local_scenario_relations_function<'py>(
    module: &pyo3::Bound<'py, pyo3::types::PyModule>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyCFunction>> {
    pyo3::wrap_pyfunction!(build_local_scenario_relations, module)
}
