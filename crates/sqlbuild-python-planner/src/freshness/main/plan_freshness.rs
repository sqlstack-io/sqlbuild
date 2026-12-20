//! Observe sources in the run scope, then propagate their impact through the planner graph.

use crate::freshness::_helpers::planning::{observe_plan, propagation};
use crate::freshness::_helpers::support::text;
use crate::freshness::models::Observer;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_project::planner_phases::main::replace::replace;

/// Only warehouse observation belongs to the run's observability scope.
pub(crate) fn plan_freshness<'py>(
    scope: &Bound<'py, PyAny>,
    run_scope: &Bound<'py, PyAny>,
    (observer, sources): (Observer<'py>, Vec<Bound<'py, PyAny>>),
    state: impl FnOnce() -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>, Bound<'py, PyAny>)>,
) -> PyResult<Bound<'py, PyAny>> {
    let result = within(run_scope, |_| {
        let (database, schemas, exists) = state()?;
        observe_plan(
            (observer, sources),
            text(scope.py(), "planning"),
            true,
            (&database, &schemas, &exists),
        )
    })?;
    let impact = propagation(&result, scope)?;
    replace(&result, &[("propagation", impact)])
}
