//! Register command connection and warehouse resolution.

use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;

use crate::bindings::_helpers::command_runtime::warehouses::describe_connection_warehouse;
use crate::bindings::_helpers::command_runtime::warehouses::resolve_command_warehouse;
use crate::bindings::_helpers::command_runtime::warehouses::validate_cli_warehouse;
use crate::bindings::_helpers::command_runtime::{connection, preview_target, warehouse_scope};
use sqlbuild_python_base::command_runtime::main::register_adapters::register_adapters;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(describe_connection_warehouse, module)?,
            wrap_pyfunction!(resolve_command_warehouse, module)?,
            wrap_pyfunction!(validate_cli_warehouse, module)?,
        ],
    )?;
    register_adapters(module)?;
    warehouse_scope::install_context(module)?;
    warehouse_scope::register(module)?;
    connection::register(module)?;
    preview_target::register(module)
}
