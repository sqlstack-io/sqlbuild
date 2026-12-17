//! Register the yaml entries functions and classes.

use crate::discovery::_helpers::sources::yaml_entries::parse_schema_document;
use crate::discovery::_helpers::sources::yaml_entries::parse_sources_document;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the yaml entries functions and classes.
pub fn register_yaml_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [parse_schema_document, parse_sources_document]);
    Ok(())
}
