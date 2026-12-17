//! Register the python node graph functions and classes.

use crate::graph::_helpers::python_nodes::python_node_graph::build_python_node_graph;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the python node graph functions and classes.
pub fn register_python_node_graph(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [build_python_node_graph]);
    Ok(())
}
