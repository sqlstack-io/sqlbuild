//! The models of a project whose headers declare semantics, read from their native header values.

use std::sync::Arc;

use sqlbuild_model_config::semantic_layer::models::HeaderSemantics;

use crate::model_files::main::native_binds_schema::native_binds_schema;
use crate::model_files::main::native_header_semantics::native_header_semantics;
use crate::semantic_layer::constants::MODEL_SCHEMA_KEY;
use crate::semantic_layer::models::{LayerModel, ModelSource, UnreadModel};

/// Every model whose header declares `semantic (...)`, or the first model whose block cannot be read here, which the model's own check reports unless the model binds a schema.
pub fn layer_models(sources: &[ModelSource]) -> Result<Vec<LayerModel>, UnreadModel> {
    let mut models: Vec<LayerModel> = Vec::new();
    for source in sources {
        let schema_bound: bool = native_binds_schema(&source.values, MODEL_SCHEMA_KEY);
        let found = match native_header_semantics(&source.values, (&source.path, &source.name)) {
            Ok(found) => found,
            Err(error) => {
                return Err(UnreadModel {
                    name: source.name.clone(),
                    schema_bound,
                    reason: error.message,
                });
            }
        };
        let Some(semantics): Option<HeaderSemantics> = found else {
            continue;
        };
        models.push(LayerModel {
            name: source.name.clone(),
            path: source.path.clone(),
            contents: Arc::clone(&source.contents),
            semantics,
            schema_bound,
        });
    }
    Ok(models)
}
