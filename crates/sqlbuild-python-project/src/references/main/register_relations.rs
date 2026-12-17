//! Register the relations functions and classes.

use crate::references::_helpers::relations::extract_relation_names;
use crate::references::_helpers::relations::runtime_project_relations;
use crate::references::main::match_project_relation::match_project_relation;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the relations functions and classes.
pub fn register_relations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            extract_relation_names,
            match_project_relation,
            runtime_project_relations
        ]
    );
    Ok(())
}
