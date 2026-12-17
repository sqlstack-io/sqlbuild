//! Register the source relations functions and classes.

use crate::planner_scope::main::build_source_load_entries::build_source_load_entries_entry;
use crate::references::main::render_source_relation::render_source_relation;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the source relations functions and classes.
pub fn register_source_relations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [build_source_load_entries_entry, render_source_relation]
    );
    Ok(())
}
