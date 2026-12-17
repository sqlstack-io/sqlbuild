//! Register the projection functions and classes.

use crate::microbatches::_helpers::projection::coverage;
use crate::microbatches::_helpers::projection::latest;
use crate::microbatches::_helpers::projection::replay;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the projection functions and classes.
pub fn register_projection(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(coverage, module)?,
            wrap_pyfunction!(replay, module)?,
            wrap_pyfunction!(latest, module)?,
        ],
    )?;
    Ok(())
}
