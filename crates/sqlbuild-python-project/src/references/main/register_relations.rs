//! Register the relations functions and classes.

use crate::references::_helpers::relations::extract_relation_names;
use crate::references::_helpers::relations::runtime_project_relations;
use crate::references::main::match_project_relation::match_project_relation;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the relations functions and classes.
pub fn register_relations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(extract_relation_names, module)?,
            wrap_pyfunction!(match_project_relation, module)?,
            wrap_pyfunction!(runtime_project_relations, module)?,
        ],
    )?;
    Ok(())
}
