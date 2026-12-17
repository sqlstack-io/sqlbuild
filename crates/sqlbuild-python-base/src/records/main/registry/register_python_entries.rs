//! Register every `#[python_entry]` function the linked binding crates define.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::boundary::models::PythonEntry;

/// Register every `#[python_entry]` function the linked binding crates define.
pub fn register_python_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    for entry in inventory::iter::<PythonEntry> {
        (entry.0)(module)?;
    }
    Ok(())
}
