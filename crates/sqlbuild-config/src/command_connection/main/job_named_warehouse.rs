//! The warehouse a job's `warehouse` setting names on the selected target.

use sqlbuild_core::text::main::python_strip::python_strip;

use crate::command_connection::_helpers::named_warehouse::named_warehouse;
use crate::command_connection::constants::WAREHOUSE_ERROR_CODE;
use crate::command_connection::errors::CommandConnectionError;
use crate::command_connection::models::AuthoredWarehouse;
use crate::command_connection::types::WarehouseNames;

/// The warehouse `job`'s `warehouse` setting names on `target` (its name and the names it defines, each with its warehouse and defining file); `value` is `None` when the setting is not text. C261 for an empty or non-text setting, a name the target does not define, or no selected target.
pub fn job_named_warehouse(
    job: &str,
    value: Option<&str>,
    target: Option<(&str, &WarehouseNames)>,
) -> Result<AuthoredWarehouse, CommandConnectionError> {
    let problem: Option<&str> = match value {
        None => Some("a warehouse that is not text"),
        Some(name) if python_strip(name).is_empty() => Some("an empty warehouse name"),
        Some(_) => None,
    };
    let (Some(name), None, Some((target_name, warehouses))) = (value, problem, target) else {
        return Err(CommandConnectionError::User {
            code: Some(WAREHOUSE_ERROR_CODE),
            message: format!(
                "job {job} sets {}",
                problem.unwrap_or("a warehouse name, but no target is selected to look it up in")
            ),
            help: Some(
                "set warehouse in the job's [settings] to a name from the target's [targets.<target>.warehouses], such as \"large\", or build with --no-job-settings"
                    .to_owned(),
            ),
        });
    };
    named_warehouse(
        (
            &format!("job {job}"),
            format!("job {job} warehouse = \"{name}\""),
        ),
        (target_name, name.to_owned()),
        warehouses,
    )
    .map_err(|error| match error {
        CommandConnectionError::User {
            code,
            message,
            help,
        } => CommandConnectionError::User {
            code,
            message,
            help: help.map(|help| format!("{help}; or build with --no-job-settings")),
        },
        other @ CommandConnectionError::ProjectConfig(_) => other,
    })
}
