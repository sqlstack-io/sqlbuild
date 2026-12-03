//! The error for a warehouse name a target does not define.

use sqlbuild_core::text::main::python_str_repr::python_str_repr;

use crate::command_connection::constants::{SETTING_SNIPPET_INDENT, WAREHOUSE_ERROR_CODE};
use crate::command_connection::errors::CommandConnectionError;

/// C261 for `subject` (such as `job nightly` or a target's `build_warehouse` setting) naming `name`, which `target`'s `[targets.<target>.warehouses]` does not define; `defined` are the names it does.
#[must_use]
pub(crate) fn unknown_warehouse_name(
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
