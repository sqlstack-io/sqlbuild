//! Config values shared by model inputs and compiled model views.

use crate::compiled_views::models::{NativeCompiledModel, NativeModelInput};
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Read the config mapping without projecting a native model's config through Python.
pub fn config_values<'py>(model: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    if let Ok(view) = model.cast::<NativeCompiledModel>() {
        return view.get().read(model.py(), |record, py| {
            native_field(record.host.config.bind(py), "values")
        });
    }
    if let Ok(input) = model.cast::<NativeModelInput>() {
        return input.get().read(model.py(), |record, py| {
            native_field(record.host.config.bind(py), "values")
        });
    }
    native_field(&native_field(model, "config")?, "values")
}
