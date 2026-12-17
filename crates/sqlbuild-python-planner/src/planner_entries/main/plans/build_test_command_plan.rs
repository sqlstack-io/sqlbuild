//! Project selected SQL tests from canonical static state.

use crate::planner_entries::_helpers::plans::command_plans;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// Project selected SQL tests from canonical static state.
#[inline]
pub fn build_test_command_plan<'py>(
    (project, dialect): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (scope, relations): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    case_name: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    command_plans::build_test_command_plan((project, dialect), (scope, relations), case_name)
}
