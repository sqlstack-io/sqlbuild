//! The warehouse a target's `<group>_warehouse` names, through its `[targets.<target>.warehouses]`.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_config::command_connection::constants::LOCAL_CONFIG_FILENAME;
use sqlbuild_config::command_connection::errors::CommandConnectionError;
use sqlbuild_config::command_connection::main::authored_warehouse::authored_warehouse;
use sqlbuild_config::command_connection::models::AuthoredWarehouse;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;

/// The warehouse `group` uses on `target_name`: the local target's `<group>_warehouse` name, else the project target's, resolved through both targets' `warehouses` (local over project). `Ok(None)` when neither sets one; the inner error is C261 for a name the target does not define.
pub fn target_group_warehouse(
    (project_config, local_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    (target_name, group): (&str, &str),
) -> PyResult<Result<Option<AuthoredWarehouse>, CommandConnectionError>> {
    let project_target: Bound<'_, PyAny> =
        mapping_get(&native_field(project_config, "targets")?, target_name)?;
    let local_target: Bound<'_, PyAny> =
        mapping_get(&native_field(local_config, "targets")?, target_name)?;
    let mut names: BTreeMap<String, (String, &'static str)> = BTreeMap::new();
    for (target, file_name) in [
        (&project_target, PROJECT_CONFIG_FILENAME),
        (&local_target, LOCAL_CONFIG_FILENAME),
    ] {
        if target.is_none() {
            continue;
        }
        let defined: BTreeMap<String, String> = native_field(target, "warehouses")?.extract()?;
        names.extend(
            defined
                .into_iter()
                .map(|(name, warehouse)| (name, (warehouse, file_name))),
        );
    }
    let setting = |target: &Bound<'_, PyAny>| -> PyResult<Option<String>> {
        if target.is_none() {
            return Ok(None);
        }
        native_field(target, &format!("{group}_warehouse"))?.extract()
    };
    Ok(authored_warehouse(
        (target_name, group),
        (setting(&local_target)?, setting(&project_target)?),
        &names,
    ))
}
