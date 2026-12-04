//! The warehouse a target's `<group>_warehouse` names, through its `[targets.<target>.warehouses]`.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_config::command_connection::errors::CommandConnectionError;
use sqlbuild_config::command_connection::main::authored_warehouse::authored_warehouse;
use sqlbuild_config::command_connection::models::AuthoredWarehouse;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;

use crate::contracts::main::target_warehouse_names::target_warehouse_names;

/// The warehouse `group` uses on `target_name`: the local target's `<group>_warehouse` name, else the project target's, resolved through both targets' `warehouses` (local over project). `Ok(None)` when neither sets one; the inner error is C261 for a name the target does not define.
pub fn target_group_warehouse(
    (project_config, local_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    (target_name, group): (&str, &str),
) -> PyResult<Result<Option<AuthoredWarehouse>, CommandConnectionError>> {
    let setting = |config: &Bound<'_, PyAny>| -> PyResult<Option<String>> {
        let target: Bound<'_, PyAny> = mapping_get(&native_field(config, "targets")?, target_name)?;
        if target.is_none() {
            return Ok(None);
        }
        native_field(&target, &format!("{group}_warehouse"))?.extract()
    };
    Ok(authored_warehouse(
        (target_name, group),
        (setting(local_config)?, setting(project_config)?),
        &target_warehouse_names((project_config, local_config), target_name)?,
    ))
}
