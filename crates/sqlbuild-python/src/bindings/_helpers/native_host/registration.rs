//! Register `_native.HOST_ENTRIES`, the host table the import test checks, and host functions.

use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::types::PyTuple;
use sqlbuild_host::entries::main::host_entry_labels::host_entry_labels;
use sqlbuild_python_front::discovered_sets::main::register_discover_runner::register_discover_runner;

use crate::bindings::_helpers::native_host::discover_runner::run_discover;

use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::node_failures::main::register_node_failures::register_node_failures;
use sqlbuild_python_planner::live_reads::main::register_live_reads::register_live_reads;
use sqlbuild_python_planner::planner_warehouse::main::reads::register_exception_types::register_exception_types;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add(
        "HOST_ENTRIES",
        PyTuple::new(module.py(), host_entry_labels())?,
    )?;
    register_exception_types(module)?;
    module.add_class::<Dialect>()?;
    register_node_failures(module)?;
    register_live_reads(module)?;
    register_discover_runner(run_discover);
    sqlbuild_python_base::orchestration_reads::main::register_orchestration_declarations::register_orchestration_declarations(module)
}
