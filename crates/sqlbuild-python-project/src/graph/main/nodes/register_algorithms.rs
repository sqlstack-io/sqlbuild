//! Register the algorithms functions and classes.

use crate::graph::_helpers::nodes::algorithms::invert_edges;
use crate::graph::_helpers::nodes::algorithms::path_nodes;
use crate::graph::_helpers::nodes::algorithms::transitive_closure;
use crate::graph::main::nodes::transitive_closure_many::transitive_closure_many;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the algorithms functions and classes.
pub fn register_algorithms(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            transitive_closure,
            transitive_closure_many,
            invert_edges,
            path_nodes
        ]
    );
    Ok(())
}
