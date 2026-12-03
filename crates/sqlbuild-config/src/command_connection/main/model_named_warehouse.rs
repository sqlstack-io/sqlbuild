//! The warehouse a model's own `warehouse` setting names on the build target.

use crate::command_connection::_helpers::named_warehouse::named_warehouse;
use crate::command_connection::errors::CommandConnectionError;
use crate::command_connection::models::AuthoredWarehouse;
use crate::command_connection::types::WarehouseNames;

/// The warehouse model `model`'s `warehouse = "name"` means on `target` (its name and the warehouse names it defines); C261 when the target does not define the name.
pub fn model_named_warehouse(
    model: &str,
    name: &str,
    (target_name, warehouses): (&str, &WarehouseNames),
) -> Result<AuthoredWarehouse, CommandConnectionError> {
    named_warehouse(
        (
            &format!("model {model}"),
            format!("model {model} warehouse = \"{name}\""),
        ),
        (target_name, name.to_owned()),
        warehouses,
    )
}
