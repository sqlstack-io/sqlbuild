//! The primary and foreign keys a model's header declares.

use crate::compiled_views::main::compiled_models::native_model::native_model;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_model_config::header_metadata::models::DeclaredKeys;

/// The keys the model's header declares; none for a model built outside the native compiler.
pub fn declared_keys(model: &Bound<'_, PyAny>) -> PyResult<DeclaredKeys> {
    let Some(view) = native_model(model)? else {
        return Ok(DeclaredKeys::default());
    };
    view.read(model.py(), |record, _py| {
        Ok(record
            .schema
            .as_ref()
            .map(|schema| schema.host.keys.clone())
            .unwrap_or_default())
    })
}
