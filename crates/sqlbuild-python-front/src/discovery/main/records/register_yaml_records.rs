//! Register the yaml records functions and classes.

use crate::discovery::_helpers::records::yaml_records::load_yaml_document;
use crate::discovery::_helpers::records::yaml_records::load_yaml_files;
use crate::discovery::main::records::discover_schema_files::discover_schema_files;
use crate::discovery::main::records::discover_source_files::discover_source_files;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the yaml records functions and classes.
pub fn register_yaml_records(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(discover_source_files, module)?,
            wrap_pyfunction!(discover_schema_files, module)?,
            wrap_pyfunction!(load_yaml_files, module)?,
            wrap_pyfunction!(load_yaml_document, module)?,
        ],
    )?;
    Ok(())
}
