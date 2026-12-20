//! `target/semantic.json`: the project's semantic layer as one document per file that declares it.

use serde_json::{Value, json};

use crate::semantic_layer::_helpers::documents::{file_document, model_document};
use crate::semantic_layer::constants::SEMANTIC_JSON_VERSION;
use crate::semantic_layer::models::SemanticDocumentInput;

/// The `target/semantic.json` text of `input`: model headers in path order, then semantic files.
#[must_use]
pub fn semantic_json(input: SemanticDocumentInput<'_>) -> String {
    let mut models: Vec<_> = input.models.iter().collect();
    models.sort_by(|left, right| left.path.cmp(&right.path));
    let mut documents: Vec<Value> = models
        .into_iter()
        .map(|model| {
            let relation: &str = input
                .relations
                .get(&model.name)
                .map_or(&model.name, String::as_str);
            model_document(model, relation)
        })
        .collect();
    documents.extend(
        input
            .files
            .iter()
            .filter_map(|(path, text)| file_document(path, text)),
    );
    let spine: Option<Value> = input.spine.map(|spine| {
        let relation: &str = input
            .relations
            .get(&spine.model)
            .map_or(&spine.model, String::as_str);
        json!({ "relation": relation, "column": spine.column, "granularity": spine.granularity })
    });
    let mut document = json!({ "semantic_version": SEMANTIC_JSON_VERSION });
    if let Some(spine) = spine {
        document["time_spine"] = spine;
    }
    document["documents"] = Value::Array(documents);
    serde_json::to_string_pretty(&document).unwrap_or_default() + "\n"
}
