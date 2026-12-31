//! A model's semantic declarations as the cross-file checks read them.

use std::sync::Arc;

use dagnet_project::orchestration_files::models::FilePosition;
use sqlbuild_model_config::semantic_layer::models::HeaderSemantics;
use sqlbuild_sqltext::compiler::models::AuthoredValue;

/// One model whose header declares `semantic (...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerModel {
    pub name: String,
    /// The project-relative path of the model file.
    pub path: String,
    /// The whole authored file, which errors find their position in.
    pub contents: Arc<str>,
    pub semantics: HeaderSemantics,
    /// Whether the header binds a SCHEMA, whose columns the checks cannot see.
    pub schema_bound: bool,
}

/// `[semantic] time_spine`: the model of one row per period and its period column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeSpineSetting {
    pub model: String,
    pub column: String,
    pub granularity: String,
    /// The spine model's declared columns, empty when its header declares none.
    pub declared_columns: Vec<String>,
    /// The project file that sets it and where.
    pub site: (String, FilePosition),
}

/// One model file as the semantic layer reads it.
#[derive(Clone, Debug)]
pub struct ModelSource {
    pub name: String,
    /// The project-relative path of the model file.
    pub path: String,
    pub contents: Arc<str>,
    /// The header's native authored values.
    pub values: Arc<[(String, AuthoredValue)]>,
}

/// What `target/semantic.json` is written from.
#[derive(Clone, Copy, Debug)]
pub struct SemanticDocumentInput<'a> {
    /// Every model whose header declares semantics.
    pub models: &'a [LayerModel],
    /// Each model's warehouse relation, by model name.
    pub relations: &'a std::collections::HashMap<String, String>,
    /// Each semantic file's project-relative path and text, in path order.
    pub files: &'a [(String, String)],
    pub spine: Option<&'a TimeSpineSetting>,
}

/// A model whose semantic block discovery cannot read, so the cross-file checks are skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadModel {
    pub name: String,
    /// Whether it binds a SCHEMA, whose columns its keys may name and discovery does not read.
    pub schema_bound: bool,
    /// Why the header's block does not read here, as the model's own check words it.
    pub reason: String,
}
