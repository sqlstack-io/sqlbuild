//! Register the ceremonial select functions and classes.

use crate::attachments::_helpers::ceremonial_select::omitted_ceremonial_select;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the ceremonial select functions and classes.
pub fn register_ceremonial_select(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [omitted_ceremonial_select]);
    Ok(())
}
