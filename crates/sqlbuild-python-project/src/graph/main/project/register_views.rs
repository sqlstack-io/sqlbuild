//! Register the views functions and classes.

use crate::graph::_helpers::project::views::lineage_graph_names;
use crate::graph::_helpers::project::views::lineage_graph_views;
use crate::graph::_helpers::project::views::native_graph_from_views;
use crate::graph::_helpers::project::views::native_graph_keys;
use crate::graph::main::project::compiled_graph_keys::compiled_graph_keys;
use crate::graph::main::project::native_graph_from_edges::native_graph_from_edges;
use crate::graph::main::project::project_lineage_views::project_lineage_views;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the views functions and classes.
pub fn register_views(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            native_graph_keys,
            compiled_graph_keys,
            lineage_graph_names,
            lineage_graph_views,
            project_lineage_views,
            native_graph_from_views,
            native_graph_from_edges
        ]
    );
    Ok(())
}
