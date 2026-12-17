//! Register the ceremonial select functions and classes.

use crate::attachments::_helpers::ceremonial_select::omitted_ceremonial_select;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the ceremonial select functions and classes.
pub fn register_ceremonial_select(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(omitted_ceremonial_select, module)?],
    )?;
    Ok(())
}
