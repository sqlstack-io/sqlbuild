//! Which functions a planned build leaves out, and what decided it: `--no-functions`, a job, the target or the project.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyFrozenSet};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_project::compiled_project::constants::{
    BUILD_FUNCTIONS_SOURCES_KEY, FUNCTIONS_NOT_BUILT_KEY,
};
use sqlbuild_python_project::compiled_views::main::project::functions::functions;
use sqlbuild_python_project::graph::main::nodes::native_key::native_key;
use sqlbuild_python_project::job_settings::main::given_settings::given_settings;

use crate::compile_driver::_helpers::jobs::job_node_settings::configured_decision;
use crate::compile_driver::models::{PlannedJobSettings, UnbuiltFunctions};

const BUILD_FUNCTIONS_SETTING: &str = "build_functions";
const NO_FUNCTIONS_OPTION: &str = "--no-functions";

/// The project's functions the build leaves out, and each source that decided with its value.
pub(crate) fn unbuilt_functions<'py>(
    project: &Bound<'py, PyAny>,
    job_settings: Option<&PlannedJobSettings>,
    options: &Bound<'py, PyAny>,
) -> PyResult<UnbuiltFunctions<'py>> {
    let py: Python<'py> = project.py();
    let configured: Option<(String, bool)> =
        native_field(options, "configured_build_functions")?.extract()?;
    let no_functions: bool = !native_field(options, "build_functions")?.is_truthy()?
        || given_settings().contains(BUILD_FUNCTIONS_SETTING);
    let mut keys: Vec<Bound<'py, PyAny>> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut sources: BTreeMap<String, bool> = BTreeMap::new();
    for function in functions(project)?.try_iter()? {
        let key: Bound<'py, PyAny> = native_field(&function?, "key")?;
        let object: ObjectKey = native_key(&key)?;
        let (builds, source) = if no_functions {
            (false, Some(NO_FUNCTIONS_OPTION.to_owned()))
        } else {
            job_settings.map_or_else(
                || configured_decision(configured.as_ref()),
                |settings| settings.decides_function(&object, configured.as_ref()),
            )
        };
        if let Some(source) = source {
            sources.insert(source, builds);
        }
        if !builds {
            keys.push(key);
            names.push(object.1);
        }
    }
    Ok(UnbuiltFunctions {
        keys: PyFrozenSet::new(py, keys)?,
        names,
        sources,
    })
}

/// The plan with the functions it leaves out and what decided whether it builds functions; unchanged when nothing decided.
pub(crate) fn with_build_functions_sources<'py>(
    plan_output: Bound<'py, PyAny>,
    unbuilt: &UnbuiltFunctions<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    if unbuilt.sources.is_empty() {
        return Ok(plan_output);
    }
    let metadata: Bound<'py, PyDict> = native_field(&plan_output, "metadata")?
        .cast_into::<PyDict>()?
        .copy()?;
    metadata.set_item(BUILD_FUNCTIONS_SOURCES_KEY, &unbuilt.sources)?;
    if !unbuilt.names.is_empty() {
        metadata.set_item(FUNCTIONS_NOT_BUILT_KEY, &unbuilt.names)?;
    }
    replaced(&plan_output, &[("metadata", metadata.into_any())])
}
