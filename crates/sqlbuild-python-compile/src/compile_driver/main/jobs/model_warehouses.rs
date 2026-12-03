//! The warehouse each SQL model's own `warehouse` setting names on the build target.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyDict;
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_config::command_connection::main::setting_named_warehouse::setting_named_warehouse;
use sqlbuild_core::cli_text::models::WarehousePlacement;
use sqlbuild_model_config::model_validation::constants::MODEL_WAREHOUSE_KEY;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::compile_driver::main::session_warehouse_support::session_warehouse_support;
use sqlbuild_python_front::contracts::main::expanded_named_warehouse::expanded_named_warehouse;
use sqlbuild_python_front::contracts::main::raised_connection_error::raised_connection_error;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_front::contracts::main::target_warehouse_names::target_warehouse_names;
use sqlbuild_python_project::graph::main::nodes::native_key::native_key;
use sqlbuild_python_project::planner_phases::main::config_str::config_str;

use crate::compile_driver::types::NamedWarehouse;

/// Each model that names its own warehouse, with the name.
fn named_models(project: &Bound<'_, PyAny>) -> PyResult<Vec<(ObjectKey, String)>> {
    let mut named: Vec<(ObjectKey, String)> = Vec::new();
    for model in native_field(project, "models")?.try_iter()? {
        let model: Bound<'_, PyAny> = model?;
        if let Some(name) = config_str(&model, MODEL_WAREHOUSE_KEY)? {
            named.push((native_key(&native_field(&model, "key")?)?, name));
        }
    }
    Ok(named)
}

/// Each model's own `warehouse` by key: its name, and the warehouse it means on the build target's `[targets.<target>.warehouses]`, expanded (`C261` for a name the target does not define), or why it is not applied when the adapter has no session warehouse.
pub fn model_warehouses(
    (project, discovered): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
) -> PyResult<BTreeMap<ObjectKey, NamedWarehouse>> {
    let py = project.py();
    let named: Vec<(ObjectKey, String)> = named_models(project)?;
    let mut warehouses: BTreeMap<ObjectKey, NamedWarehouse> = BTreeMap::new();
    if named.is_empty() {
        return Ok(warehouses);
    }
    let configs = (
        &native_field(discovered, "project_config")?,
        &native_field(discovered, "local_config")?,
    );
    let adapter_name: Bound<'_, PyAny> = resolve_effective_adapter_name(configs.0, configs.1)?;
    let project_dir: Bound<'_, PyAny> = native_field(discovered, "project_dir")?;
    let target: Option<String> = native_field(project, "effective_target_name")?.extract()?;
    let Some(target) = target else {
        return Ok(warehouses);
    };
    if !session_warehouse_support(py, &adapter_name, &project_dir)? {
        let reason: String = format!("{} has no warehouse", adapter_name.str()?);
        return Ok(named
            .into_iter()
            .map(|(key, name)| (key, (name, WarehousePlacement::NotApplied(reason.clone()))))
            .collect());
    }
    let names = target_warehouse_names(configs, &target)?;
    let variables: Bound<'_, PyDict> = native_field(project, "effective_vars")?.cast_into()?;
    for (key, name) in named {
        let authored =
            setting_named_warehouse(&format!("model {}", key.1), &name, (&target, &names))
                .map_err(|error| raised_connection_error(py, error))?;
        let warehouse: String = expanded_named_warehouse(&authored, &variables)?
            .map_err(|error| raised_connection_error(py, error))?;
        warehouses.insert(key, (name, WarehousePlacement::Applied(warehouse)));
    }
    Ok(warehouses)
}
