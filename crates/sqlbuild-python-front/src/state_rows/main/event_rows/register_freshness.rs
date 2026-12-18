//! Register the freshness functions and classes.

use crate::state_rows::main::event_rows::age_policy::age_policy;
use crate::state_rows::main::event_rows::equivalent::equivalent;
use crate::state_rows::main::event_rows::normalize::normalize;
use crate::state_rows::main::event_rows::version_hash::version_hash;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the freshness functions and classes.
pub fn register_freshness(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(version_hash, module)?,
            wrap_pyfunction!(normalize, module)?,
            wrap_pyfunction!(equivalent, module)?,
            wrap_pyfunction!(age_policy, module)?,
        ],
    )?;
    Ok(())
}
