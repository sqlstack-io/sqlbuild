//! The models of a project whose headers declare semantics, read from their native header values.

use std::sync::Arc;

use sqlbuild_model_config::semantic_layer::models::HeaderSemantics;

use crate::model_files::main::native_binds_schema::native_binds_schema;
use crate::model_files::main::native_header_semantics::native_header_semantics;
use crate::semantic_layer::constants::MODEL_SCHEMA_KEY;
use crate::semantic_layer::models::{LayerModel, ModelSource};

/// Every model whose header declares `semantic (...)`, or `None` when one block fails, which the model's own check reports.
#[must_use]
pub fn layer_models(sources: &[ModelSource]) -> Option<Vec<LayerModel>> {
    let mut models: Vec<LayerModel> = Vec::new();
    for source in sources {
        let Ok(found) = native_header_semantics(&source.values, (&source.path, &source.name))
        else {
            return None;
        };
        let Some(semantics): Option<HeaderSemantics> = found else {
            continue;
        };
        models.push(LayerModel {
            name: source.name.clone(),
            path: source.path.clone(),
            contents: Arc::clone(&source.contents),
            semantics,
            schema_bound: native_binds_schema(&source.values, MODEL_SCHEMA_KEY),
        });
    }
    Some(models)
}
