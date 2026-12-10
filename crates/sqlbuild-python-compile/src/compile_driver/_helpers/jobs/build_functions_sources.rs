//! Which functions a planned build leaves out, and what decided it: `--no-functions`, a job, the target or the project.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyFrozenSet};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::graph::main::job_named_functions::job_named_functions;
use sqlbuild_python_base::records::main::construct::new_plain_error::new_plain_error;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_project::compiled_project::constants::{
    BUILD_FUNCTIONS_SOURCES_KEY, FUNCTIONS_NOT_BUILT_KEY,
};
use sqlbuild_python_project::compiled_views::main::project::functions::functions;
use sqlbuild_python_project::graph::main::nodes::native_key::native_key;
use sqlbuild_python_project::graph::models::NativeProjectGraph;
use sqlbuild_python_project::job_settings::constants::BUILD_FUNCTIONS_SETTING;
use sqlbuild_python_project::job_settings::main::given_settings::given_settings;

use crate::compile_driver::_helpers::jobs::job_node_settings::{configured_decision, strings};
use crate::compile_driver::models::{PlannedJobSettings, UnbuiltFunctions};

const NO_FUNCTIONS_OPTION: &str = "--no-functions";

/// The project's functions the build leaves out, and each source that decided with its value; an ad-hoc build whose selection names a function the configuration leaves out is refused.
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
    if job_settings.is_none() && !no_functions && !names.is_empty() {
        refuse_named(project, options, configured.as_ref())?;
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

/// Refuse an ad-hoc build whose `--select` names functions while the configuration sets `build_functions = false`, as a job declaring them would be refused at compile.
fn refuse_named(
    project: &Bound<'_, PyAny>,
    options: &Bound<'_, PyAny>,
    configured: Option<&(String, bool)>,
) -> PyResult<()> {
    let Some((source, false)) = configured else {
        return Ok(());
    };
    let native: Bound<'_, NativeProjectGraph> =
        native_field(project, "lineage_graph")?.cast_into()?;
    let named: Vec<String> = job_named_functions(
        native.get().graph(),
        &strings(&native_field(options, "select")?)?,
        &strings(&native_field(options, "exclude")?)?,
    )
    .into_iter()
    .map(|(_, name)| name)
    .collect();
    if named.is_empty() {
        return Ok(());
    }
    Err(new_plain_error(
        project.py(),
        ErrorId::PlannerInput,
        &format!(
            "--select names functions {} but build_functions is false ({source}), so this build would not build them; run the job that builds functions",
            named.join(", ")
        ),
    ))
}
