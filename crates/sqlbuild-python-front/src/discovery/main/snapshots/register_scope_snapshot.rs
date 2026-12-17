//! Register the scope snapshot functions and classes.

use crate::discovery::main::snapshots::discover_scope_snapshot::discover_scope_snapshot;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the scope snapshot functions and classes.
pub fn register_scope_snapshot(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [discover_scope_snapshot]);
    Ok(())
}
