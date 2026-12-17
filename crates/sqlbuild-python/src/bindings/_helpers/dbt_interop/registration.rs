//! Register the static `sqb dbt` interop helpers.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::dbt_interop::graph;
use crate::bindings::_helpers::dbt_interop::profile;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    graph::register(module)?;
    profile::register(module)?;
    super::profile_coercion::register(module)?;
    super::profile_connection::register(module)?;
    super::reference_resolver::register(module)?;
    super::runtime_config::register(module)?;
    super::pipeline_prologue::register(module)?;
    super::plan_output::register(module)?;
    super::sqlbuild_work::register(module)?;
    super::runner::register(module)?;
    super::pipeline::register(module)
}
