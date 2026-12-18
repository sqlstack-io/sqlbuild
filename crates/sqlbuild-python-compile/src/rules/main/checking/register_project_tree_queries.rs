//! Register the project tree queries functions and classes.

use crate::rules::_helpers::checking::project_tree_queries::project_tree_child_nodes;
use crate::rules::_helpers::checking::project_tree_queries::project_tree_descendant_nodes;
use crate::rules::_helpers::checking::project_tree_queries::project_tree_glob_nodes;
use crate::rules::_helpers::checking::project_tree_queries::project_tree_read_text;
use crate::rules::_helpers::checking::project_tree_queries::project_tree_relative_parts;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the project tree queries functions and classes.
pub fn register_project_tree_queries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(project_tree_child_nodes, module)?,
            wrap_pyfunction!(project_tree_descendant_nodes, module)?,
            wrap_pyfunction!(project_tree_glob_nodes, module)?,
            wrap_pyfunction!(project_tree_relative_parts, module)?,
            wrap_pyfunction!(project_tree_read_text, module)?,
        ],
    )?;
    Ok(())
}
