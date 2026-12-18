//! Register the algorithms functions and classes.

use crate::graph::_helpers::nodes::algorithms::invert_edges;
use crate::graph::_helpers::nodes::algorithms::path_nodes;
use crate::graph::_helpers::nodes::algorithms::transitive_closure;
use crate::graph::main::nodes::transitive_closure_many::transitive_closure_many;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the algorithms functions and classes.
pub fn register_algorithms(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(transitive_closure, module)?,
            wrap_pyfunction!(transitive_closure_many, module)?,
            wrap_pyfunction!(invert_edges, module)?,
            wrap_pyfunction!(path_nodes, module)?,
        ],
    )?;
    Ok(())
}
