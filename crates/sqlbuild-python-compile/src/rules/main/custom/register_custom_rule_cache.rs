//! Register the custom rule cache functions and classes.

use pyo3::prelude::{Bound, PyModule, PyResult};

/// Register the custom rule cache functions and classes.
pub fn register_custom_rule_cache(_module: &Bound<'_, PyModule>) -> PyResult<()> {
    Ok(())
}
