//! The warehouse a model's or job's own `warehouse` setting names on a target.

use crate::command_connection::_helpers::named_warehouse::named_warehouse;
use crate::command_connection::errors::CommandConnectionError;
use crate::command_connection::models::AuthoredWarehouse;
use crate::command_connection::types::WarehouseNames;

/// The warehouse `warehouse = "name"` of `subject` (such as `model orders` or `job nightly`) means on `target` (its name and the warehouse names it defines); C261 when the target does not define the name.
pub fn setting_named_warehouse(
    subject: &str,
    name: &str,
    (target_name, warehouses): (&str, &WarehouseNames),
) -> Result<AuthoredWarehouse, CommandConnectionError> {
    named_warehouse(
        (subject, format!("{subject} warehouse = \"{name}\"")),
        (target_name, name.to_owned()),
        warehouses,
    )
}
