//! The authored warehouse a target sets for a command group.

use std::collections::BTreeMap;

use crate::command_connection::_helpers::named_warehouse::named_warehouse;
use crate::command_connection::constants::LOCAL_CONFIG_FILENAME;
use crate::command_connection::errors::CommandConnectionError;
use crate::command_connection::models::AuthoredWarehouse;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;

/// The warehouse `group` uses on `target_name`: the local target's `<group>_warehouse` name, else the project target's, resolved through `warehouses` (each name's warehouse and the file defining it, local over project); `None` when neither sets one, and C261 when the name is one the target does not define.
pub fn authored_warehouse(
    (target_name, group): (&str, &str),
    (local_name, project_name): (Option<String>, Option<String>),
    warehouses: &BTreeMap<String, (String, &'static str)>,
) -> Result<Option<AuthoredWarehouse>, CommandConnectionError> {
    let (name, file_name) = match (local_name, project_name) {
        (Some(local), _) => (local, LOCAL_CONFIG_FILENAME),
        (None, Some(project)) => (project, PROJECT_CONFIG_FILENAME),
        (None, None) => return Ok(None),
    };
    let subject: String = format!("{file_name} [targets.{target_name}] {group}_warehouse");
    let source: String = format!("{subject} = \"{name}\"");
    named_warehouse((&subject, source), (target_name, name), warehouses).map(Some)
}
