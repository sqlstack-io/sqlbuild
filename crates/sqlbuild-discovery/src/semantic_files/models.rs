//! What semantic files declare: metrics across models and semantic views.

use std::collections::BTreeMap;

use dagnet_discovery::tree::models::{ReadFailure, StageFailure};
use serde::Deserialize;

use crate::models::DiscoveryFailure;
use dagnet_project::orchestration_files::models::FilePosition;

/// Every metric and semantic view below `semantic/`, each with the file that declares it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SemanticFiles {
    pub metrics: Vec<Declared<MetricEntry>>,
    pub views: Vec<Declared<ViewEntry>>,
    /// Each file read, with its text as discovery decoded it, in path order.
    pub texts: Vec<(String, String)>,
}

/// Why the semantic files cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SemanticFailure {
    /// A layout, file or name error, as `DeclarationParseError`.
    Declaration(DiscoveryFailure),
    /// A file could not be read the way Python's `read_text` reads it.
    Unreadable {
        relative_path: String,
        failure: ReadFailure,
    },
    Stage(StageFailure),
}

impl From<StageFailure> for SemanticFailure {
    fn from(failure: StageFailure) -> Self {
        Self::Stage(failure)
    }
}

/// One named definition, the project-relative file it is in and where its name is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Declared<T> {
    pub path: String,
    pub name: String,
    pub position: FilePosition,
    pub entry: T,
}

/// One `semantic/*.toml` file as written.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SemanticFile {
    #[serde(default)]
    pub metric: BTreeMap<String, MetricEntry>,
    #[serde(default)]
    pub semantic_view: BTreeMap<String, ViewEntry>,
}

/// `[metric.<name>]`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetricEntry {
    pub agg: Option<String>,
    pub expr: Option<String>,
    pub metric: Option<String>,
    pub filter: Option<FilterEntry>,
    pub grain: Option<GrainEntry>,
    pub time_shift: Option<String>,
    pub percentile: Option<f64>,
    #[serde(default)]
    pub discrete: bool,
    #[serde(default)]
    pub approximate: bool,
    pub time_dimension: Option<String>,
    pub non_additive: Option<NonAdditiveEntry>,
    pub label: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub hidden: bool,
}

/// A metric's `filter`: row filters, or a stage's changes to the query's filters.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum FilterEntry {
    Rows(OneOrMany),
    Stage(StageFilterEntry),
}

/// `filter = { drop = [...] }`, `{ replace = [...] }` or `{ extend = [...] }`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageFilterEntry {
    pub drop: Option<Vec<String>>,
    pub replace: Option<Vec<String>>,
    pub extend: Option<Vec<String>>,
}

/// `grain = { keep_only = [...] }`, `{ exclude = [...] }` or `{ include = [...], agg = "..." }`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrainEntry {
    pub keep_only: Option<Vec<String>>,
    pub exclude: Option<Vec<String>>,
    pub include: Option<Vec<String>>,
    /// How an `include` grain's finer values aggregate back.
    pub agg: Option<String>,
}

/// `non_additive = { dimension = "...", keep = "max", window_groupings = [...] }`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NonAdditiveEntry {
    pub dimension: String,
    pub keep: Option<String>,
    #[serde(default)]
    pub window_groupings: Vec<String>,
}

/// `[semantic_view.<name>]`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewEntry {
    pub label: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub metrics: Vec<String>,
    #[serde(default)]
    pub dimensions: Vec<String>,
    #[serde(default)]
    pub default_filters: Vec<String>,
    #[serde(default)]
    pub rls: Vec<String>,
    pub export: Option<ExportEntry>,
}

/// `export = { materialized = "table", schema = "..." }`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportEntry {
    pub materialized: String,
    pub schema: Option<String>,
}

/// A string, or a list of them.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}
