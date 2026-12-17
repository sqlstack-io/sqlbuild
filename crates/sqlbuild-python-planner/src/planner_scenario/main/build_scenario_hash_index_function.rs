//! `build_scenario_hash_index` as a function of `module`.

use crate::planner_scenario::_helpers::artifacts::build_scenario_hash_index;

/// `build_scenario_hash_index` for Python callers.
#[pyo3::pyfunction]
#[pyo3(name = "build_scenario_hash_index", signature = (**kwargs))]
fn build_scenario_hash_index_keywords<'py>(
    py: pyo3::Python<'py>,
    kwargs: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyDict>> {
    let args = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "build_scenario_hash_index",
        kwargs,
        (
            &["project_name", "scenarios"],
            &["run_namespace", "prefix_length"],
        ),
    )?;
    build_scenario_hash_index(
        &args.value("project_name")?,
        &args.value("scenarios")?,
        &args.value("run_namespace")?,
        &args.value("prefix_length")?,
    )
}

/// `build_scenario_hash_index` as a function of `module`.
pub fn build_scenario_hash_index_function<'py>(
    module: &pyo3::Bound<'py, pyo3::types::PyModule>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyCFunction>> {
    pyo3::wrap_pyfunction!(build_scenario_hash_index_keywords, module)
}
