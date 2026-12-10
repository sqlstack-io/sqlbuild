//! Model ordering, selection and metadata at the migration discovery boundary.

use sqlbuild_host::entries::models::UserCodeHost;

use crate::planner_identity::main::build_function_local_hashes::build_function_local_hashes;
use crate::planner_identity::main::build_model_version_identity_metadata_json::build_model_version_identity_metadata_json;
use crate::planner_migrations::constants::MIGRATION_DISCOVERIES;
use crate::planner_migrations::models::DiscoveryMetadata;
use crate::planner_migrations::models::DiscoveryModels;
use crate::planner_migrations::types::DiscoveredModels;
use crate::planner_phases::main::inputs::runtime_field::runtime_field;
use crate::planner_warehouse::constants::MIGRATE_FROM_CONFIG_KEY;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods, PyString};
use sqlbuild_analysis::graph::main::reachable_keys::reachable_keys;
use sqlbuild_analysis::planner_migrations::main::discovery_order::discovery_order;
use sqlbuild_python_base::compile_driver::main::count_stage::count_stage;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_items::mapping_items;
use sqlbuild_python_front::model_config::main::config::config_value::config_value;
use sqlbuild_python_front::model_config::main::config::model_values::model_values;
use sqlbuild_python_project::compiled_views::main::compiled_models::deps::deps;
use sqlbuild_python_project::compiled_views::main::compiled_models::model_key::model_key;
use sqlbuild_python_project::compiled_views::main::compiled_models::name_object::name_object;
use sqlbuild_python_project::compiled_views::main::project::compiled_models::compiled_models;
use sqlbuild_python_project::graph::main::nodes::native_key::native_key;
use sqlbuild_python_project::graph::models::NativeProjectGraph;
use sqlbuild_python_project::group_plan::main::group_shared::group_shared;
use sqlbuild_python_project::planner_phases::main::object::object;
use sqlbuild_python_project::planner_scope::main::scope_data::scope_data;
use std::collections::BTreeMap;
use std::collections::HashMap;
use uuid::Uuid;

/// The project's models in discovery order and, in compile order so the first invalid declaration reported stays the same, those declaring `migrate_from`; listed once per group plan.
pub(crate) fn discovery_models<'py>(
    runtime: &Bound<'py, PyAny>,
) -> PyResult<DiscoveredModels<'py>> {
    let py = runtime.py();
    let project = runtime_field(runtime, |runtime| &runtime.project)?;
    let lineage: Bound<'_, NativeProjectGraph> =
        native_field(&project, "lineage_graph")?.cast_into()?;
    let graph: Uuid = lineage.get().id();
    let held = group_shared(
        |held: &DiscoveryModels| held.graph == graph,
        || {
            count_stage(py, MIGRATION_DISCOVERIES, 1)?;
            let mut ordered_names: Vec<String> = Vec::new();
            for item in ordered(runtime)? {
                ordered_names.push(name_object(&item)?.extract()?);
            }
            let mut declaring: Vec<String> = Vec::new();
            for item in compiled_models(&project)?.try_iter()? {
                let item = item?;
                if config_value(py, &model_values(&item)?, MIGRATE_FROM_CONFIG_KEY)?
                    .is_instance_of::<PyString>()
                {
                    declaring.push(name_object(&item)?.extract()?);
                }
            }
            Ok(DiscoveryModels {
                graph,
                ordered: ordered_names,
                declaring,
            })
        },
    )?;
    let mut by_name: HashMap<String, Bound<'py, PyAny>> = HashMap::new();
    for item in compiled_models(&project)?.try_iter()? {
        let item = item?;
        by_name.insert(name_object(&item)?.extract()?, item);
    }
    let pick = |names: &[String]| -> Vec<Bound<'py, PyAny>> {
        names.iter().map(|name| by_name[name].clone()).collect()
    };
    Ok((pick(&held.ordered), pick(&held.declaring), graph))
}

/// The version identity metadata of `models`, the discovery order of the project whose lineage graph is `graph`, built once per group plan.
pub(crate) fn discovery_metadata<'py>(
    runtime: &Bound<'py, PyAny>,
    (models, graph): (&[Bound<'py, PyAny>], Uuid),
) -> PyResult<Bound<'py, PyDict>> {
    let py = runtime.py();
    let held = group_shared(
        |held: &DiscoveryMetadata| held.graph == graph,
        || {
            Ok(DiscoveryMetadata {
                graph,
                metadata: metadata(runtime, models)?,
            })
        },
    )?;
    let result = PyDict::new(py);
    for (name, json) in &held.metadata {
        result.set_item(name, json)?;
    }
    Ok(result)
}

fn ordered<'py>(runtime: &Bound<'py, PyAny>) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let mut models: BTreeMap<String, Bound<'py, PyAny>> = BTreeMap::new();
    let mut dependencies: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for item in compiled_models(&runtime_field(runtime, |runtime| &runtime.project)?)?.try_iter()? {
        let item = item?;
        let name: String = name_object(&item)?.extract()?;
        let mut upstream: Vec<String> = Vec::new();
        for dependency in deps(&item)?.try_iter()? {
            let dependency = dependency?;
            if native_field(&dependency, "resource_type")?.eq("model")? {
                upstream.push(native_field(&dependency, "name")?.extract()?);
            }
        }
        dependencies.insert(name.clone(), upstream);
        models.insert(name, item);
    }
    Ok(discovery_order(&dependencies)
        .iter()
        .map(|name| models[name].clone())
        .collect())
}

pub(crate) fn triggered(
    models: &[Bound<'_, PyAny>],
    scope: &Bound<'_, PyAny>,
    snapshot: &Bound<'_, PyAny>,
    declared: &Bound<'_, PyDict>,
) -> PyResult<bool> {
    let scope = scope_data(scope)?;
    let selected: Vec<_> = scope.selected.iter().cloned().collect();
    let relevant = reachable_keys(&selected, &scope.upstream);
    let fingerprints = native_field(&native_field(snapshot, "fingerprints")?, "models")?;
    for item in models {
        let name = name_object(item)?;
        if relevant.contains(&native_key(&model_key(item)?)?)
            && !fingerprints.contains(&name)?
            && !declared.contains(&name)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn metadata<'py>(
    runtime: &Bound<'py, PyAny>,
    models: &[Bound<'py, PyAny>],
) -> PyResult<Vec<(String, String)>> {
    let py = runtime.py();
    let project = runtime_field(runtime, |runtime| &runtime.project)?;
    let functions = object(
        py,
        build_function_local_hashes(
            &sqlbuild_python_project::compiled_views::main::project::functions::functions(
                &project,
            )?,
            native_field(&project, "sql_analysis_dialect")?
                .extract::<Option<String>>()?
                .as_deref(),
        )?,
    )?;
    let identities = host_entry(py, UserCodeHost::BuildHookIdentities)?
        .call1((native_field(&project, "hook_functions")?,))?;
    let hooks = PyDict::new(py);
    for pair in mapping_items(&identities)?.try_iter()? {
        let pair = pair?;
        hooks.set_item(
            pair.get_item(0)?,
            native_field(&pair.get_item(1)?, "version_hash")?,
        )?;
    }
    let mut result: Vec<(String, String)> = Vec::new();
    for item in models {
        result.push((
            name_object(item)?.extract()?,
            build_model_version_identity_metadata_json(
                item,
                functions.extract::<Option<Bound<PyAny>>>()?,
                hooks.clone().into_any().extract::<Option<Bound<PyAny>>>()?,
                native_field(&project, "sql_analysis_dialect")?.extract()?,
            )?,
        ));
    }
    Ok(result)
}
