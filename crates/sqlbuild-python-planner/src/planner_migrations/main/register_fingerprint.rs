//! Register the fingerprint functions and classes.

use crate::planner_migrations::_helpers::projections::fingerprint::build_migration_fingerprint;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the fingerprint functions and classes.
pub fn register_fingerprint(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [build_migration_fingerprint]);
    Ok(())
}
