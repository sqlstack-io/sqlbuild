//! `build_scenario_relation_map` as a function of `module`.

use crate::planner_scenario::_helpers::artifacts::build_scenario_relation_map;

/// `build_scenario_relation_map` for Python callers.
#[pyo3::pyfunction]
#[pyo3(name = "build_scenario_relation_map", signature = (**kwargs))]
fn build_scenario_relation_map_keywords<'py>(
    py: pyo3::Python<'py>,
    kwargs: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    let args = sqlbuild_python_base::boundary::models::KeywordArguments::read(
        py,
        "build_scenario_relation_map",
        kwargs,
        (
            &["scenario_name", "hash_prefix", "artifacts"],
            &["identifier_limit", "normalize_identifier"],
        ),
    )?;
    build_scenario_relation_map(
        (&args.value("scenario_name")?, &args.value("hash_prefix")?),
        &args.value("artifacts")?,
        (
            &args.value("identifier_limit")?,
            &args.value("normalize_identifier")?,
        ),
    )
}

/// `build_scenario_relation_map` as a function of `module`.
pub fn build_scenario_relation_map_function<'py>(
    module: &pyo3::Bound<'py, pyo3::types::PyModule>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyCFunction>> {
    pyo3::wrap_pyfunction!(build_scenario_relation_map_keywords, module)
}
