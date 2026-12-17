//! `build_scenario_hash_index` as a function of `module`.

use crate::planner_scenario::_helpers::artifacts::build_scenario_hash_index;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

const BUILD_SCENARIO_HASH_INDEX_OPTIONS: (&[&str], &[&str]) = (
    &["project_name", "scenarios"],
    &["run_namespace", "prefix_length"],
);

/// `build_scenario_hash_index` for Python callers.
#[python_entry("build_scenario_hash_index", keywords = BUILD_SCENARIO_HASH_INDEX_OPTIONS)]
fn build_scenario_hash_index_keywords<'py>(
    args: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::types::PyDict>> {
    build_scenario_hash_index(
        &args.value("project_name")?,
        &args.value("scenarios")?,
        &args.value("run_namespace")?,
        &args.value("prefix_length")?,
    )
}
