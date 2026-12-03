//! Looking a warehouse name up in a target's `[targets.<target>.warehouses]`.

use std::collections::BTreeMap;

use sqlbuild_core::text::main::python_str_repr::python_str_repr;

use crate::command_connection::constants::{SETTING_SNIPPET_INDENT, WAREHOUSE_ERROR_CODE};
use crate::command_connection::errors::CommandConnectionError;
use crate::command_connection::models::AuthoredWarehouse;

/// The warehouse `name` means on `target_name`, from `warehouses` (each name's warehouse and the file defining it), as `subject` (such as `--warehouse` or a target's `build_warehouse` setting) names it, shown as `source`; C261 when the target does not define the name.
pub(crate) fn named_warehouse(
    (subject, source): (&str, String),
    (target_name, name): (&str, String),
    warehouses: &BTreeMap<String, (String, &'static str)>,
) -> Result<AuthoredWarehouse, CommandConnectionError> {
    let Some((warehouse, warehouse_file)) = warehouses.get(&name) else {
        let defined: Vec<&str> = warehouses.keys().map(String::as_str).collect();
        return Err(unknown_warehouse_name(
            subject,
            target_name,
            (&name, &defined),
        ));
    };
    Ok(AuthoredWarehouse {
        warehouse: warehouse.clone(),
        name,
        target_name: target_name.to_owned(),
        warehouse_file: (*warehouse_file).to_owned(),
        source,
    })
}

/// C261 for `subject` naming `name`, which `target`'s `[targets.<target>.warehouses]` does not define; `defined` are the names it does.
fn unknown_warehouse_name(
    subject: &str,
    target: &str,
    (name, defined): (&str, &[&str]),
) -> CommandConnectionError {
    let section: String = format!("targets.{target}.warehouses");
    let help: String = match defined {
        [] => format!(
            "target {target} defines no warehouse names; add one:\n{SETTING_SNIPPET_INDENT}[{section}]\n{SETTING_SNIPPET_INDENT}{name} = \"ADHOC_WH\""
        ),
        _ => format!(
            "use a name target {target} defines ({}), or add {name} under [{section}]",
            defined.join(", ")
        ),
    };
    CommandConnectionError::User {
        code: Some(WAREHOUSE_ERROR_CODE),
        message: format!(
            "{subject} names warehouse {}, which target {target} does not define",
            python_str_repr(name)
        ),
        help: Some(help),
    }
}
