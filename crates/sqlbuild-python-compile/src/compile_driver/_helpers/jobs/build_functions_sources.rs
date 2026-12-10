//! Which functions a planned build leaves out, and what decided it: `--no-functions`, a job, the target or the project.

use std::collections::{BTreeMap, BTreeSet};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use serde_json::Value;
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_analysis::job_settings::main::job_named_functions::job_named_functions;
use sqlbuild_analysis::job_settings::models::DeclaredRun;
use sqlbuild_python_base::records::main::construct::new_plain_error::new_plain_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_project::compiled_project::constants::{
    BUILD_FUNCTIONS_SOURCES_KEY, FUNCTIONS_NOT_BUILT_KEY,
};
use sqlbuild_python_project::compiled_views::main::project::functions::functions;
use sqlbuild_python_project::graph::main::nodes::native_key::native_key;
use sqlbuild_python_project::graph::models::NativeProjectGraph;
use sqlbuild_python_project::job_settings::constants::{
    BUILD_FUNCTIONS_SETTING, FUNCTION_NODE_KINDS,
};
use sqlbuild_python_project::job_settings::main::given_settings::given_settings;

use crate::compile_driver::_helpers::jobs::job_node_settings::{configured_decision, strings};
use crate::compile_driver::models::{PlannedJobSettings, UnbuiltFunctions};

const NO_FUNCTIONS_OPTION: &str = "--no-functions";

/// The project's functions the build leaves out, and each source that decided with its value; a build whose `--select` names a function the configuration leaves out is refused.
pub(crate) fn unbuilt_functions(
    project: &Bound<'_, PyAny>,
    job_settings: Option<&PlannedJobSettings>,
    options: &Bound<'_, PyAny>,
) -> PyResult<UnbuiltFunctions> {
    let configured: Option<(String, bool)> =
        native_field(options, "configured_build_functions")?.extract()?;
    let no_functions: bool = !native_field(options, "build_functions")?.is_truthy()?
        || given_settings().contains(BUILD_FUNCTIONS_SETTING);
    let mut keys: Vec<ObjectKey> = Vec::new();
    let mut configured_out: Vec<ObjectKey> = Vec::new();
    let mut sources: BTreeMap<String, bool> = BTreeMap::new();
    for function in functions(project)?.try_iter()? {
        let object: ObjectKey = native_key(&native_field(&function?, "key")?)?;
        let (builds, source) = if no_functions {
            (false, Some(NO_FUNCTIONS_OPTION.to_owned()))
        } else {
            job_settings.map_or_else(
                || configured_decision(configured.as_ref()),
                |settings| settings.decides_function(&object, configured.as_ref()),
            )
        };
        if !builds
            && !no_functions
            && source.as_ref() == configured.as_ref().map(|(source, _)| source)
        {
            configured_out.push(object.clone());
        }
        if let Some(source) = source {
            sources.insert(source, builds);
        }
        if !builds {
            keys.push(object);
        }
    }
    if !configured_out.is_empty() {
        refuse_named(project, options, (configured.as_ref(), &configured_out))?;
    }
    Ok(UnbuiltFunctions { keys, sources })
}

/// The plan with the functions it leaves out and what decided whether it builds functions; unchanged when nothing decided.
pub(crate) fn with_build_functions_sources<'py>(
    plan_output: Bound<'py, PyAny>,
    unbuilt: &UnbuiltFunctions,
) -> PyResult<Bound<'py, PyAny>> {
    if unbuilt.sources.is_empty() {
        return Ok(plan_output);
    }
    let metadata: Bound<'py, PyDict> = native_field(&plan_output, "metadata")?
        .cast_into::<PyDict>()?
        .copy()?;
    metadata.set_item(BUILD_FUNCTIONS_SOURCES_KEY, &unbuilt.sources)?;
    if !unbuilt.keys.is_empty() {
        let names: Vec<&str> = unbuilt.keys.iter().map(|(_, name)| name.as_str()).collect();
        metadata.set_item(FUNCTIONS_NOT_BUILT_KEY, names)?;
    }
    replaced(&plan_output, &[("metadata", metadata.into_any())])
}

/// Refuse a build whose `--select` names functions of `left_out`, which the configuration's `build_functions = false` leaves out, as a job declaring them would be refused at compile.
fn refuse_named(
    project: &Bound<'_, PyAny>,
    options: &Bound<'_, PyAny>,
    (configured, left_out): (Option<&(String, bool)>, &[ObjectKey]),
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
    .filter(|key| left_out.contains(key))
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

/// Each function the selection of a named job that sets `setting` holds, with the job that decides it: one that builds it, else one that doesn't, unless a named job leaving `setting` unset holds it too, which leaves it to the configured value. A group names its members.
pub(crate) fn function_jobs(
    graph: &ProjectGraph,
    (declared, named): (&BTreeMap<String, DeclaredRun>, &[String]),
    setting: &str,
) -> BTreeMap<ObjectKey, (String, bool)> {
    let mut jobs: Vec<&String> = Vec::new();
    for name in named {
        match declared.get(name) {
            Some(DeclaredRun::JobGroup { members }) => jobs.extend(members),
            Some(DeclaredRun::Job { .. }) => jobs.push(name),
            None => {}
        }
    }
    let mut decided: BTreeMap<ObjectKey, (String, bool)> = BTreeMap::new();
    let mut unset: BTreeSet<ObjectKey> = BTreeSet::new();
    for job in jobs {
        let Some(DeclaredRun::Job { settings, .. }) = declared.get(job) else {
            continue;
        };
        let Some(Ok(keys)) = graph.jobs.as_ref().and_then(|resolved| resolved.get(job)) else {
            continue;
        };
        let builds: Option<bool> = settings.get(setting).and_then(Value::as_bool);
        for key in keys
            .iter()
            .filter(|key| FUNCTION_NODE_KINDS.contains(&key.0.as_str()))
        {
            let Some(builds) = builds else {
                unset.insert(key.clone());
                continue;
            };
            let entry = decided
                .entry(key.clone())
                .or_insert_with(|| (job.clone(), builds));
            if builds && !entry.1 {
                *entry = (job.clone(), true);
            }
        }
    }
    decided.retain(|key, (_, builds)| *builds || !unset.contains(key));
    decided
}
