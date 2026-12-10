//! What a build's run context says about its named jobs.

use crate::compile_driver::types::JobRunContext;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_project::compiled_project::constants::{
    BUILD_FUNCTIONS_SOURCES_KEY, JOB_FULL_REFRESH_KEY, JOB_WAREHOUSES_KEY, RUN_TESTS_SOURCES_KEY,
};
use sqlbuild_python_project::compiled_project::main::named_warehouses::named_warehouses;

/// The jobs whose models the planned build rebuilds, each job's warehouse its nodes run on, and what decided whether its SQL tests run and whether it creates functions.
pub fn job_run_context(pipeline: &Bound<'_, PyAny>) -> PyResult<JobRunContext> {
    let metadata: Bound<'_, PyAny> =
        native_field(&native_field(pipeline, "plan_output")?, "metadata")?;
    let refreshing: Bound<'_, PyAny> = mapping_get(&metadata, JOB_FULL_REFRESH_KEY)?;
    let jobs: Vec<String> = if refreshing.is_none() {
        Vec::new()
    } else {
        refreshing
            .try_iter()?
            .map(|job| job?.extract())
            .collect::<PyResult<_>>()?
    };
    let sources = |key: &str| -> PyResult<Vec<(String, bool)>> {
        Ok(mapping_get(&metadata, key)?
            .extract::<Option<std::collections::BTreeMap<String, bool>>>()?
            .unwrap_or_default()
            .into_iter()
            .collect())
    };
    Ok((
        jobs,
        named_warehouses(&metadata, JOB_WAREHOUSES_KEY)?,
        (
            sources(RUN_TESTS_SOURCES_KEY)?,
            sources(BUILD_FUNCTIONS_SOURCES_KEY)?,
        ),
    ))
}
