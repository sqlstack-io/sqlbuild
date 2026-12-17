//! Register the projection functions and classes.

use crate::dag_artifact::_helpers::projection::dagster_asset_plans;
use crate::dag_artifact::_helpers::projection::dagster_check_plans;
use crate::dag_artifact::_helpers::projection::dagster_selected_asset_nodes;
use crate::dag_artifact::_helpers::projection::rivers_asset_plans;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the projection functions and classes.
pub fn register_projection(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            dagster_asset_plans,
            dagster_check_plans,
            dagster_selected_asset_nodes,
            rivers_asset_plans
        ]
    );
    Ok(())
}
