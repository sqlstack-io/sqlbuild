//! Register the locations functions and classes.

use crate::discovery::_helpers::project::locations::project_relative_path;
use crate::discovery::main::project::yaml_entry_line::yaml_entry_line;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the locations functions and classes.
pub fn register_locations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [yaml_entry_line, project_relative_path]);
    Ok(())
}
