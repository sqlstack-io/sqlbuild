//! Register the native dbt event stream.

use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};

use crate::dbt_events::models::{DbtEventStream, DbtEventStreamUpdate};

/// Register the dbt event stream classes and the node row renderer.
pub fn register_dbt_events(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<DbtEventStream>()?;
    module.add_class::<DbtEventStreamUpdate>()?;
    Ok(())
}
