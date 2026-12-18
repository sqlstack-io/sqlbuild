//! Type aliases shared by result output.

use pyo3::prelude::{Bound, PyAny};
use sqlbuild_host::models::ScenarioRunResult;

/// Scenario results as the executor returns them.
pub type ScenarioResults<'py> = Vec<ScenarioRunResult<Bound<'py, PyAny>>>;

/// What the build JSON document renders beside the executor result: the plan, the Python node and check results, and the run ID and cost.
pub type BuildJsonInputs<'py> = (
    Bound<'py, PyAny>,
    (Option<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>),
    (Option<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>),
);
