//! Register the fixture context functions and classes.

use crate::planner_strategy::_helpers::fixtures::fixture_context::build_relation_fixture_context;
use crate::planner_strategy::_helpers::fixtures::fixture_context::fixture_planning_work_info;
use crate::planner_strategy::models::RelationFixturePlanningContext;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the fixture context functions and classes.
pub fn register_fixture_context(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<RelationFixturePlanningContext>()?;
    add_functions!(
        module,
        [build_relation_fixture_context, fixture_planning_work_info]
    );
    Ok(())
}
