//! `target/semantic.json`: the project's semantic layer as one document per file that declares it.

use serde_json::{Value, json};

use crate::semantic_layer::_helpers::documents::{file_document, model_document};
use crate::semantic_layer::constants::SEMANTIC_JSON_VERSION;
use crate::semantic_layer::models::SemanticDocumentInput;

/// The `target/semantic.json` text of `input`: model headers in path order, then semantic files; or why a semantic file does not read.
pub fn semantic_json(input: SemanticDocumentInput<'_>) -> Result<String, String> {
    let names: Vec<&str> = input
        .models
        .iter()
        .map(|model| model.name.as_str())
        .collect();
    let mut models: Vec<_> = input.models.iter().collect();
    models.sort_by(|left, right| left.path.cmp(&right.path));
    let mut documents: Vec<Value> = models
        .into_iter()
        .map(|model| {
            let relation: &str = input
                .relations
                .get(&model.name)
                .map_or(&model.name, String::as_str);
            model_document(model, relation, &names)
        })
        .collect();
    for (path, text) in input.files {
        documents.push(file_document(path, text)?);
    }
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
    serde_json::to_string_pretty(&document)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}
