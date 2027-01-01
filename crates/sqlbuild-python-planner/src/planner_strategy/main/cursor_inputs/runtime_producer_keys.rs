//! The selected keys whose relations this run produces, so cursor bounds on them wait for the run.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyFrozenSet;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The selected keys whose relations this run produces: every selected source only when it loads.
pub fn runtime_producer_keys<'py>(scope: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let selected = native_field(scope, "selected_keys")?;
    if selected.is_none() || native_field(scope, "load_sources")?.is_truthy()? {
        return Ok(selected);
    }
    let mut keys: Vec<Bound<'py, PyAny>> = Vec::new();
    for key in selected.try_iter()? {
        let key = key?;
        if !native_field(&key, "resource_type")?.eq("source")? {
            keys.push(key);
        }
    }
    Ok(PyFrozenSet::new(scope.py(), keys)?.into_any())
}
