//! `build_scenario_relation_map` as a function of `module`.

use crate::planner_scenario::_helpers::artifacts::build_scenario_relation_map;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

const BUILD_SCENARIO_RELATION_MAP_OPTIONS: (&[&str], &[&str]) = (
    &["scenario_name", "hash_prefix", "artifacts"],
    &["identifier_limit", "normalize_identifier"],
);

/// `build_scenario_relation_map` for Python callers.
#[python_entry("build_scenario_relation_map", keywords = BUILD_SCENARIO_RELATION_MAP_OPTIONS)]
fn build_scenario_relation_map_keywords<'py>(
    args: KeywordArguments<'py>,
) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
    build_scenario_relation_map(
        (&args.value("scenario_name")?, &args.value("hash_prefix")?),
        &args.value("artifacts")?,
        (
            &args.value("identifier_limit")?,
            &args.value("normalize_identifier")?,
        ),
    )
}
