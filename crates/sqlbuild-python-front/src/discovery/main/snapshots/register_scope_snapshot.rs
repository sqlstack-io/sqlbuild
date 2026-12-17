//! Register the scope snapshot functions and classes.

use crate::discovery::main::snapshots::discover_scope_snapshot::discover_scope_snapshot;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the scope snapshot functions and classes.
pub fn register_scope_snapshot(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(discover_scope_snapshot, module)?])?;
    Ok(())
}
