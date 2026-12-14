//! The build-wide settings the named jobs give a build.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use serde_json::Value;
use sqlbuild_analysis::job_settings::constants::WAREHOUSE_SETTING;
use sqlbuild_analysis::job_settings::errors::NodeJobSettingsError;
use sqlbuild_analysis::job_settings::main::resolve_job_settings::resolve_job_settings;
use sqlbuild_analysis::job_settings::models::{DeclaredRun, ResolvedJobSettings};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::compile_driver::main::session_warehouse_support::session_warehouse_support;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_front::contracts::main::target_warehouse_names::target_warehouse_names;
use sqlbuild_python_front::discovery::main::project::discover_project_configuration::discover_project_configuration;

use crate::job_settings::_helpers::job_catalog::job_scope_target;
use crate::job_settings::_helpers::job_run_settings::job_run_settings;
use crate::job_settings::main::job_declarations::job_declarations;
use crate::job_settings::main::job_selector_error::job_selector_error;
use crate::job_settings::main::job_setting_conflict::job_setting_conflict;
use crate::job_settings::main::with_job_scope::with_job_scope;

/// Whether whole-run `name` = `value` suits a whole build: a warehouse name the build target defines, on an adapter with a session warehouse. Any other value is left to each node's check, which reports an unknown name (`C261`), or shows the name not applied on an adapter without a warehouse, where the command, or a location's run, can report it.
fn applies_to_whole_run(
    py: Python<'_>,
    (name, value): (&str, &Value),
    directory: &Bound<'_, PyAny>,
) -> PyResult<bool> {
    if name != WAREHOUSE_SETTING {
        return Ok(false);
    }
    let discovered: Bound<'_, PyAny> = discover_project_configuration(py, directory)?;
    let configs = (
        &native_field(&discovered, "project_config")?,
        &native_field(&discovered, "local_config")?,
    );
    let adapter_name: Bound<'_, PyAny> = resolve_effective_adapter_name(configs.0, configs.1)?;
    if !session_warehouse_support(py, &adapter_name, directory)? {
        return Ok(false);
    }
    let (Some(target), Some(warehouse)) = (job_scope_target()?, value.as_str()) else {
        return Ok(false);
    };
    Ok(target_warehouse_names(configs, &target)?.contains_key(warehouse))
}

/// The named jobs' build-wide and shared whole-run settings, less `given`; or `S027`.
pub(crate) fn named_job_build_settings(
    py: Python<'_>,
    (selectors, given): (&[String], &BTreeSet<String>),
    (directory, selected_target): (&Path, Option<String>),
) -> PyResult<BTreeMap<String, Value>> {
    let scope = (directory.to_path_buf(), selected_target, false);
    with_job_scope(scope, || {
        scoped_job_build_settings(py, (selectors, given), directory)
    })
}

/// Each job `selectors` name, a group's jobs included, with its settings that `given` leaves to it; or `S027`.
pub(crate) fn each_named_job_settings(
    py: Python<'_>,
    (selectors, given): (&[String], &BTreeSet<String>),
    (directory, selected_target): (&Path, Option<String>),
) -> PyResult<BTreeMap<String, BTreeMap<String, Value>>> {
    let scope = (directory.to_path_buf(), selected_target, false);
    with_job_scope(scope, || {
        let Some(declared) = job_declarations(py)? else {
            return Ok(BTreeMap::new());
        };
        let resolved: ResolvedJobSettings = resolved(py, declared, (selectors, given))?;
        Ok(resolved
            .named
            .into_iter()
            .filter_map(|job| match resolved.declared.get(&job) {
                Some(DeclaredRun::Job { settings, .. }) => Some((job, settings.clone())),
                _ => None,
            })
            .collect())
    })
}

/// The named jobs' settings `given` leaves to them, or their conflict (`S027`) or selector failure.
fn resolved(
    py: Python<'_>,
    declared: BTreeMap<String, DeclaredRun>,
    (selectors, given): (&[String], &BTreeSet<String>),
) -> PyResult<ResolvedJobSettings> {
    match resolve_job_settings(declared, (selectors, given), None) {
        Ok(resolved) => Ok(resolved),
        Err(NodeJobSettingsError::Conflict(conflict)) => Err(job_setting_conflict(py, &conflict)),
        Err(NodeJobSettingsError::Selector(failure)) => Err(job_selector_error(py, &failure)),
    }
}

/// A job run's `settings` less its `warehouse` when the project's adapter has no session warehouse, where each node shows the name not applied; any other name stays, so an undefined one fails (`C261`).
pub(crate) fn job_run_whole_settings(
    py: Python<'_>,
    mut settings: BTreeMap<String, Value>,
    directory: &Path,
) -> PyResult<BTreeMap<String, Value>> {
    if !settings.contains_key(WAREHOUSE_SETTING) {
        return Ok(settings);
    }
    let bound: Bound<'_, PyAny> = directory.into_pyobject(py)?.into_any();
    let discovered: Bound<'_, PyAny> = discover_project_configuration(py, &bound)?;
    let adapter_name: Bound<'_, PyAny> = resolve_effective_adapter_name(
        &native_field(&discovered, "project_config")?,
        &native_field(&discovered, "local_config")?,
    )?;
    if !session_warehouse_support(py, &adapter_name, &bound)? {
        settings.remove(WAREHOUSE_SETTING);
    }
    Ok(settings)
}

/// [`named_job_build_settings`] of the jobs the running command's job scope declares.
pub(crate) fn scoped_job_build_settings(
    py: Python<'_>,
    (selectors, given): (&[String], &BTreeSet<String>),
    directory: &Path,
) -> PyResult<BTreeMap<String, Value>> {
    let Some(declared) = job_declarations(py)? else {
        return Ok(BTreeMap::new());
    };
    let resolved: ResolvedJobSettings = resolved(py, declared, (selectors, given))?;
    let directory: Bound<'_, PyAny> = directory.into_pyobject(py)?.into_any();
    let mut agreed: BTreeMap<String, Value> = resolved.build;
    for (name, value) in resolved.whole_run {
        if applies_to_whole_run(py, (&name, &value), &directory)? {
            agreed.insert(name, value);
        }
    }
    job_run_settings(&directory, agreed)
}
