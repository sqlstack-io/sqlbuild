//! Register the observation functions and classes.

use crate::freshness::_helpers::observation::observe_adapter_sources_freshness;
use crate::freshness::_helpers::observation::observe_configured_source_freshness;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the observation functions and classes.
pub fn register_observation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(observe_configured_source_freshness, module)?,
            wrap_pyfunction!(observe_adapter_sources_freshness, module)?,
        ],
    )?;
    Ok(())
}
