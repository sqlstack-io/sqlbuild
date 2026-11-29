//! Plan only the named SQL tests, such as a local run's copies of tests that read a cursor window.

use std::collections::HashSet;

use crate::planner_entries::_helpers::plans::plan_output::named_test_entries;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::native_host::models::Dialect;

/// The planned entries of the tests in `names`, by own or parent name, within `case_name`.
#[inline]
pub fn plan_named_tests<'py>(
    (project, dialect): (&Bound<'py, PyAny>, &Bound<'py, Dialect>),
    names: &HashSet<String>,
    case_name: &Bound<'py, PyAny>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    named_test_entries((project, dialect), names, case_name)
}
