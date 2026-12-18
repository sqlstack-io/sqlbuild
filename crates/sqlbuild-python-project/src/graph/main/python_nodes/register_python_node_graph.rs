//! Register the python node graph functions and classes.

use crate::graph::_helpers::python_nodes::python_node_graph::build_python_node_graph;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the python node graph functions and classes.
pub fn register_python_node_graph(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(build_python_node_graph, module)?])?;
    Ok(())
}
