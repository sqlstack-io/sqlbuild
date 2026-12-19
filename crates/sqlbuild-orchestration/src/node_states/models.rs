//! Node states, their versioned in-memory views and the state changes pushed on the change stream.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use axum::body::Bytes;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::snapshots::models::SnapshotNode;
use crate::warehouse_metadata::models::{
    CatalogNodeBuild, CatalogNodeChecks, CatalogNodeOutcome, CatalogNodeRecord,
};
use dagnet_store::store::models::ControlStore;

/// The state fields of a `CatalogNodeRecord`, with the same meaning, and the status every page shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NodeState {
    pub last_build: Option<CatalogNodeBuild>,
    pub last_outcome: Option<CatalogNodeOutcome>,
    pub definition_changed: bool,
    pub checks: CatalogNodeChecks,
    /// The node's one build status, which pages show as it is.
    #[serde(default)]
    pub status: NodeBuildStatus,
    /// When the status was reached: the last build, or the last run for a node without a table.
    #[serde(default)]
    pub status_at: Option<DateTime<Utc>>,
    /// A source's newest freshness observation of its current relation; absent for other nodes and before one is observed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_freshness: Option<SourceFreshness>,
}

/// A source's newest observation, judged against its `freshness.age_policy` as `sqb freshness` judges it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SourceFreshness {
    /// The loaded-at value's age when it was observed against the policy; null without a policy or a timestamp value.
    pub status: Option<FreshnessStatus>,
    /// The newest loaded-at value observed, when the source is observed by a timestamp.
    pub loaded_at: Option<DateTime<Utc>>,
    pub checked_at: DateTime<Utc>,
    pub warn_after_seconds: Option<u64>,
    pub error_after_seconds: Option<u64>,
}

/// The source name and relation a freshness observation names, as source sensors match them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ObservedSource {
    pub(crate) source_name: String,
    pub(crate) database: Option<String>,
    pub(crate) schema: Option<String>,
    pub(crate) table: Option<String>,
}

/// How old a source's data was when observed, against its age policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FreshnessStatus {
    Pass,
    Warn,
    Error,
}

/// Where a node stands: built and current, or why not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NodeBuildStatus {
    /// Built, or run successfully for a node without a table, and up to date.
    Current,
    /// Its definition changed since its last build.
    Changed,
    /// An upstream node has newer data than its last build.
    Behind,
    /// Its last attempt failed.
    Failed,
    /// Never built, or never run for a node without a table.
    #[default]
    NotBuilt,
    /// A source, which SQLBuild reads but never builds.
    Source,
}

/// Every current node's state at one version; `snapshot_id` is null before the first publication.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NodeStatesRecord {
    pub snapshot_id: Option<Uuid>,
    pub version: u64,
    pub states: BTreeMap<String, NodeState>,
    /// What the default `sqb build --changed` would run; null until the location plans it for the current snapshot.
    #[serde(default)]
    pub changed_build: Option<ChangedBuild>,
}

/// The nodes the default `sqb build --changed` runs, as the location last planned it from the synced copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ChangedBuild {
    /// The publication generation it was planned for.
    pub generation: i64,
    /// When the server received it.
    pub reported_at: DateTime<Utc>,
    /// Models and seeds the warehouse has never built, as `kind:name`; each running node is in exactly one list, the first that applies in field order.
    #[serde(default)]
    pub never_built: Vec<String>,
    /// Loader and source loads and reloads.
    #[serde(default)]
    pub loads: Vec<String>,
    /// Python nodes.
    #[serde(default)]
    pub python_assets: Vec<String>,
    /// Models and seeds that run for a change of their own.
    pub changed: Vec<String>,
    /// Models and seeds that run only because an upstream they read runs.
    pub downstream: Vec<String>,
    /// Why the location's plan failed or which models it couldn't plan, with the nodes it did plan; absent when every model planned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failing: Option<String>,
}

/// The stored node lists of a changed build, or why its plan failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ChangedBuildNodes {
    #[serde(default)]
    pub(crate) never_built: Vec<String>,
    #[serde(default)]
    pub(crate) loads: Vec<String>,
    #[serde(default)]
    pub(crate) python_assets: Vec<String>,
    pub(crate) changed: Vec<String>,
    pub(crate) downstream: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) failing: Option<String>,
}

/// A location's plan of the default `sqb build --changed`, fenced to its reader session and generation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangedBuildReport {
    pub session_id: Uuid,
    pub generation: i64,
    /// The running nodes by list, each node in one; a location older than these lists sends none of the first three, which read as empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub never_built: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loads: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub python_assets: Vec<String>,
    pub changed: Vec<String>,
    pub downstream: Vec<String>,
    /// Why the plan failed (empty lists) or which models it couldn't plan (the lists of the rest).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failing: Option<String>,
}

/// A serialized response and the entity tag naming its snapshot and state version.
#[derive(Clone, Debug)]
pub struct CachedJson {
    pub etag: Option<String>,
    pub body: Bytes,
}

/// This server's views, keyed by location and target; clones share them.
#[derive(Clone, Debug)]
pub struct NodeStateCache {
    pub(crate) store: ControlStore,
    pub(crate) targets: crate::node_states::types::TargetCaches,
    pub(crate) updates: tokio::sync::broadcast::Sender<NodeStatusUpdate>,
}

/// One target's current view; `refresh` serializes the store reads that replace it.
#[derive(Debug, Default)]
pub(crate) struct TargetCache {
    pub(crate) target_hash: String,
    pub(crate) view: RwLock<Option<Arc<TargetView>>>,
    pub(crate) refresh: tokio::sync::Mutex<()>,
    pub(crate) dirty: AtomicBool,
    pub(crate) scheduled: AtomicBool,
    /// A store signal named this target since its last refresh, so the refresh pushes a notice even when nothing changed.
    pub(crate) announce: AtomicBool,
    /// Open change streams of this target; a signal refreshes a watched target and drops an unwatched one.
    pub(crate) watchers: AtomicUsize,
    /// The serialized check list, dropped by every signal that names the target.
    pub(crate) checks: Mutex<HeldChecks>,
}

/// A target's check list and the signal generation it was read at; a signal bumps the generation and drops the list.
#[derive(Debug, Default)]
pub(crate) struct HeldChecks {
    pub(crate) generation: u64,
    pub(crate) list: Option<HeldCheckList>,
}

/// A serialized check list, tagged by its snapshot and content, and the snapshot it was read under.
#[derive(Clone, Debug)]
pub(crate) struct HeldCheckList {
    pub(crate) snapshot_id: Option<Uuid>,
    pub(crate) json: CachedJson,
}

/// One change stream's hold on its target, which keeps the target's view refreshed until it drops.
#[derive(Debug)]
pub(crate) struct NodeStatesWatch {
    pub(crate) entry: Arc<TargetCache>,
}

impl Drop for NodeStatesWatch {
    fn drop(&mut self) {
        self.entry.watchers.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One version of a target's states; its states body is serialized at most once.
#[derive(Debug)]
pub(crate) struct TargetView {
    pub(crate) version: u64,
    pub(crate) catalog: Arc<SnapshotCatalog>,
    pub(crate) states: Arc<BTreeMap<String, NodeState>>,
    pub(crate) changed_build: Option<Arc<ChangedBuild>>,
    pub(crate) states_body: tokio::sync::OnceCell<Bytes>,
}

/// A snapshot's node records without their states, and the definition fields the states derive from.
#[derive(Debug, Default)]
pub(crate) struct SnapshotCatalog {
    pub(crate) snapshot_id: Option<Uuid>,
    pub(crate) records: Vec<CatalogNodeRecord>,
    pub(crate) inputs: Vec<(String, SnapshotNode)>,
    /// The serialized records, which every state version of the snapshot lists.
    pub(crate) body: tokio::sync::OnceCell<Bytes>,
}

/// One target's serialized `node_status` event data.
#[derive(Clone, Debug)]
pub(crate) struct NodeStatusUpdate {
    pub(crate) location_id: Uuid,
    pub(crate) target_hash: String,
    pub(crate) data: Arc<str>,
}
