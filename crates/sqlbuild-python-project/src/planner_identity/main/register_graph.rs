//! Register the graph functions and classes.

use crate::planner_identity::_helpers::graph::build_downstream_deps;
use crate::planner_identity::_helpers::graph::build_downstream_model_name_closure;
use crate::planner_identity::_helpers::graph::build_execution_edge_origins;
use crate::planner_identity::_helpers::graph::build_execution_upstream_deps;
use crate::planner_identity::_helpers::graph::check_buildability;
use crate::planner_identity::_helpers::graph::missing_upstream_message;
use crate::planner_identity::_helpers::graph::topologically_order_keys;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the graph functions and classes.
pub fn register_graph(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_execution_upstream_deps,
            build_execution_edge_origins,
            build_downstream_deps,
            topologically_order_keys,
            build_downstream_model_name_closure,
            check_buildability,
            missing_upstream_message
        ]
    );
    Ok(())
}
