//! Register command connection and warehouse resolution.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::command_runtime::warehouses::describe_connection_warehouse;
use crate::bindings::_helpers::command_runtime::warehouses::resolve_command_warehouse;
use crate::bindings::_helpers::command_runtime::warehouses::validate_cli_warehouse;
use crate::bindings::_helpers::command_runtime::{connection, preview_target, warehouse_scope};
use sqlbuild_python_base::add_functions;
use sqlbuild_python_base::command_runtime::main::register_adapters::register_adapters;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            describe_connection_warehouse,
            resolve_command_warehouse,
            validate_cli_warehouse
        ]
    );
    register_adapters(module)?;
    warehouse_scope::register(module)?;
    connection::register(module)?;
    preview_target::register(module)
}
