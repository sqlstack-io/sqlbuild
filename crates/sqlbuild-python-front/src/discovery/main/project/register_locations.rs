//! Register the locations functions and classes.

use crate::discovery::_helpers::project::locations::project_relative_path;
use crate::discovery::main::project::yaml_entry_line::yaml_entry_line;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the locations functions and classes.
pub fn register_locations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(yaml_entry_line, module)?,
            wrap_pyfunction!(project_relative_path, module)?,
        ],
    )?;
    Ok(())
}
