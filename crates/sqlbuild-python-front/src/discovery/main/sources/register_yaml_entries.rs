//! Register the yaml entries functions and classes.

use crate::discovery::_helpers::sources::yaml_entries::parse_schema_document;
use crate::discovery::_helpers::sources::yaml_entries::parse_sources_document;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the yaml entries functions and classes.
pub fn register_yaml_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(parse_schema_document, module)?,
            wrap_pyfunction!(parse_sources_document, module)?,
        ],
    )?;
    Ok(())
}
