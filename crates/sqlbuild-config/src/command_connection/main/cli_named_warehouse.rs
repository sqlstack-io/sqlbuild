//! The warehouse a `--warehouse` name means on the selected target.

use std::collections::BTreeMap;

use sqlbuild_core::text::main::python_str_repr::python_str_repr;

use crate::command_connection::_helpers::named_warehouse::named_warehouse;
use crate::command_connection::constants::WAREHOUSE_ERROR_CODE;
use crate::command_connection::errors::CommandConnectionError;
use crate::command_connection::models::AuthoredWarehouse;

/// The warehouse `--warehouse name` means on `target` (its name and the warehouse names it defines, each with its warehouse and defining file); C261 when the target does not define the name, or when no target is selected to look it up in.
pub fn cli_named_warehouse(
    name: &str,
    target: Option<(&str, &BTreeMap<String, (String, &'static str)>)>,
) -> Result<AuthoredWarehouse, CommandConnectionError> {
    let Some((target_name, warehouses)) = target else {
        return Err(CommandConnectionError::User {
            code: Some(WAREHOUSE_ERROR_CODE),
            message: format!(
                "--warehouse {} names a warehouse of the selected target, but no target is selected",
                python_str_repr(name)
            ),
            help: Some(
                "select a target with --target, or set default_target in sqlbuild_project.toml"
                    .to_owned(),
            ),
        });
    };
    named_warehouse(
        ("--warehouse", format!("--warehouse {name}")),
        (target_name, name.to_owned()),
        warehouses,
    )
}
