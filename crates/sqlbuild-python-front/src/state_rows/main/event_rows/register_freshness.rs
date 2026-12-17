//! Register the freshness functions and classes.

use crate::state_rows::main::event_rows::age_policy::age_policy;
use crate::state_rows::main::event_rows::equivalent::equivalent;
use crate::state_rows::main::event_rows::normalize::normalize;
use crate::state_rows::main::event_rows::version_hash::version_hash;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the freshness functions and classes.
pub fn register_freshness(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [version_hash, normalize, equivalent, age_policy]);
    Ok(())
}
