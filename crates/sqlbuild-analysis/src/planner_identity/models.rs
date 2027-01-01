//! Planner identity, pruning and graph-order data.

use std::collections::{HashMap, HashSet};

pub use dagnet_planner::planner_identity::models::GraphKey;

use crate::assembly::project::types::ObjectKey;

/// One SQL test woven into its targets' execution dependencies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecutionTest {
    pub key: ObjectKey,
    pub scope_deps: Vec<ObjectKey>,
    pub table_function: bool,
}

/// A function definition's fingerprint fields, already rendered as text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FunctionFingerprintFields {
    pub language: String,
    pub arguments: Vec<(String, String)>,
    pub returns: String,
    pub return_columns: Vec<(String, String)>,
    pub runtime_version: String,
    pub entry_point: String,
    pub packages: Vec<String>,
    /// A Python table function's frame library; other functions have none.
    pub dataframe: Option<String>,
    pub body_sql: String,
}

/// Names that changed or run this time, per resource kind, for stale-selection classification.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StalenessNames {
    pub models: HashSet<String>,
    pub seeds: HashSet<String>,
    pub sources: HashSet<String>,
}

/// Graph inputs of selected-model stale warning classification.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StalenessGraph {
    pub upstream_deps: HashMap<GraphKey, Vec<GraphKey>>,
    pub selected_model_names: Vec<String>,
    pub run: StalenessNames,
    pub changed: StalenessNames,
}

/// A selected model that builds on changed upstreams outside the run set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaleWarning {
    pub model_name: String,
    pub trigger_names: Vec<String>,
}

/// What satisfies an upstream dependency of a selected key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AvailableUpstreams {
    pub satisfied_keys: HashSet<GraphKey>,
    pub existing_relations: HashSet<String>,
    pub deferred_relations: Option<HashSet<String>>,
}

/// What a missing-upstream message offers to fix the misses with, all from configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissingUpstreamFixes {
    /// The active target, named as where the upstreams are missing.
    pub target: Option<String>,
    /// The target a deferring plan reads unselected models and seeds from, named as where those are missing.
    pub deferred_to: Option<String>,
    /// Targets the active target may clone from, to defer to or clone the upstreams from.
    pub origins: Vec<String>,
    /// The origins `--defer-to` accepts: project targets, offered only when this plan does not defer already.
    pub deferrable: Vec<String>,
    /// The clone command's `--to`, needed when the active target is not the default one.
    pub clone_to: Option<String>,
}

/// One upstream dependency missing from both scope and warehouse, with its dependents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingUpstream {
    pub key: GraphKey,
    pub required_by: Vec<GraphKey>,
}
