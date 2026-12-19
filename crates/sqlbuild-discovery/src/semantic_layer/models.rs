//! A model's semantic declarations as the cross-file checks read them.

use std::sync::Arc;

use crate::orchestration_files::models::FilePosition;
use sqlbuild_model_config::semantic_layer::models::HeaderSemantics;

/// One model whose header declares `semantic (...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerModel {
    pub name: String,
    /// The project-relative path of the model file.
    pub path: String,
    /// The whole authored file, which errors find their position in.
    pub contents: Arc<str>,
    pub semantics: HeaderSemantics,
}

/// `[semantic] time_spine`: the model of one row per period and its period column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeSpineSetting {
    pub model: String,
    pub column: String,
    /// The spine model's declared columns, empty when its header declares none.
    pub declared_columns: Vec<String>,
    /// The project file that sets it and where.
    pub site: (String, FilePosition),
}
