//! The loaders a checked plan refuses, as the Python node runtime looks them up.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Each loader the plan refuses, by source name, with the refusal its node fails with.
pub fn load_refusals<'py>(plan: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
    let refusals: Bound<'py, PyDict> = PyDict::new(plan.py());
    for entry in native_field(plan, "source_load_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let refusal: Bound<'py, PyAny> = native_field(&entry, "privilege_refusal")?;
        if !refusal.is_none() {
            refusals.set_item(native_field(&entry, "name")?, refusal)?;
        }
    }
    Ok(refusals)
}
