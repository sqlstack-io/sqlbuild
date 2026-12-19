//! The layer models and time spine of a project, read from its models' native header values.

use std::sync::Arc;

use sqlbuild_model_config::header_metadata::main::parse_header_metadata::parse_header_metadata;
use sqlbuild_model_config::semantic_layer::main::header_semantics::header_semantics;
use sqlbuild_model_config::types::AuthoredNode;
use sqlbuild_sqltext::compiler::models::AuthoredValue;

use crate::_helpers::file_positions::position;
use crate::model_files::_helpers::header_columns::{COLUMNS_KEY, NULL_VALUE};
use crate::model_files::_helpers::native_nodes::{NativeNode, dict_entries};
use crate::semantic_layer::models::{LayerModel, ModelSource, TimeSpineSetting};

/// The value `key` has in `values`, as a native node.
fn entry<'a>(values: &'a [(String, AuthoredValue)], key: &str) -> Option<NativeNode<'a>> {
    dict_entries(values)
        .into_iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| NativeNode::Value(value))
}

/// Every model whose header declares `semantic (...)`, or `None` when one block fails, which the model's own check reports.
#[must_use]
pub fn layer_models(sources: &[ModelSource]) -> Option<Vec<LayerModel>> {
    let mut models: Vec<LayerModel> = Vec::new();
    for source in sources {
        let read = |key: &str| entry(&source.values, key);
        let null: NativeNode<'_> = NativeNode::Value(&NULL_VALUE);
        if let Some(semantics) = header_semantics(read, &null, (&source.path, &source.name)).ok()? {
            models.push(LayerModel {
                name: source.name.clone(),
                path: source.path.clone(),
                contents: Arc::clone(&source.contents),
                semantics,
            });
        }
    }
    Some(models)
}

/// The columns `source`'s header declares, empty when it declares none or they fail to parse.
fn declared_columns(source: &ModelSource) -> Vec<String> {
    let Some(columns) = entry(&source.values, COLUMNS_KEY) else {
        return Vec::new();
    };
    let null: NativeNode<'_> = NativeNode::Value(&NULL_VALUE);
    parse_header_metadata(&columns, &null, &source.path)
        .columns
        .map(|parsed| {
            parsed
                .iter()
                .filter_map(|column| column.name.text())
                .collect()
        })
        .unwrap_or_default()
}

/// `[semantic] time_spine` naming `model` and `column`, reported at its key in `project_file`.
#[must_use]
pub fn time_spine_setting(
    (model, column): (&str, &str),
    (project_file, project_text): (&str, &str),
    sources: &[ModelSource],
) -> TimeSpineSetting {
    let offset: usize = project_text.find("time_spine").unwrap_or(0);
    TimeSpineSetting {
        model: model.to_owned(),
        column: column.to_owned(),
        declared_columns: sources
            .iter()
            .find(|source| source.name == model)
            .map(declared_columns)
            .unwrap_or_default(),
        site: (project_file.to_owned(), position(project_text, offset)),
    }
}
