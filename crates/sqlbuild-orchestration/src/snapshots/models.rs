//! Snapshot inputs are data only: no executable user objects cross into the control plane.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::runs::types::{PreparedPublication, SnapshotSlots};

/// A compiled node and its display-only source. SQL and Python are never run by the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SnapshotNode {
    pub kind: String,
    pub definition: Value,
    pub raw_sql: Option<String>,
    pub compiled_sql: Option<String>,
    pub python_source: Option<String>,
}

/// Decoded snapshots by ID, the memory budget their decoding shares, and what the cache did since its last summary.
#[derive(Debug)]
pub(crate) struct SnapshotNodeCache {
    pub(crate) slots: std::sync::Mutex<DecodedSnapshots>,
    /// One permit per MiB a read may decode into; a read waits for its estimate, capped at the whole budget.
    pub(crate) budget: tokio::sync::Semaphore,
    /// Estimated decoded bytes kept before the least recently used snapshot is dropped; the newest is always kept.
    pub(crate) capacity: std::sync::atomic::AtomicU64,
    /// Reads served decoded, reads that decoded, snapshots dropped, and microseconds spent waiting for the budget.
    pub(crate) counts: [std::sync::atomic::AtomicU64; 4],
}

/// The decoded snapshots kept; a larger `used` is more recent.
#[derive(Debug)]
pub(crate) struct DecodedSnapshots {
    pub(crate) clock: u64,
    pub(crate) slots: Vec<DecodedSnapshot>,
}

/// One snapshot's nodes, decoded by the first reader that needs them while later ones wait.
#[derive(Debug)]
pub(crate) struct DecodedSnapshot {
    pub(crate) snapshot_id: Uuid,
    pub(crate) used: u64,
    /// The estimated decoded size; 0 until the decode finishes.
    pub(crate) bytes: u64,
    pub(crate) cell: std::sync::Arc<tokio::sync::OnceCell<crate::snapshots::types::SnapshotNodes>>,
}

/// Estimated decoded bytes of snapshots the server keeps for every reader to share; 512 MiB unless the server config sets `snapshot_cache`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotCacheLimit(pub u64);

impl Default for SnapshotCacheLimit {
    fn default() -> Self {
        Self(crate::snapshots::constants::DEFAULT_SNAPSHOT_CACHE_BYTES)
    }
}

/// Values cached once per snapshot, each in a scope such as a location target; a larger `used` is more recent.
#[derive(Debug)]
pub(crate) struct SnapshotCells<S, T> {
    /// Counts lookups, so a larger `used` is more recent.
    pub(crate) clock: u64,
    pub(crate) slots: Vec<SnapshotCell<S, T>>,
}

/// One snapshot's value, made by the first reader that needs it while later ones wait.
#[derive(Debug)]
pub(crate) struct SnapshotCell<S, T> {
    pub(crate) scope: S,
    pub(crate) snapshot_id: Uuid,
    pub(crate) used: u64,
    pub(crate) cell: std::sync::Arc<tokio::sync::OnceCell<T>>,
}

impl<S, T> SnapshotCells<S, T> {
    pub(crate) const fn new() -> Self {
        Self {
            clock: 0,
            slots: Vec::new(),
        }
    }
}

impl SnapshotNodeCache {
    pub(crate) const fn new() -> Self {
        Self {
            slots: std::sync::Mutex::new(DecodedSnapshots {
                clock: 0,
                slots: Vec::new(),
            }),
            budget: tokio::sync::Semaphore::const_new(
                crate::snapshots::constants::SNAPSHOT_DECODE_BUDGET_MIB as usize,
            ),
            capacity: std::sync::atomic::AtomicU64::new(
                crate::snapshots::constants::DEFAULT_SNAPSHOT_CACHE_BYTES,
            ),
            counts: [const { std::sync::atomic::AtomicU64::new(0) }; 4],
        }
    }
}

/// Prepared publications by snapshot ID; snapshots never change, so an entry stays valid until evicted.
#[derive(Debug)]
pub struct PublicationCache {
    pub(crate) slots: std::sync::Mutex<SnapshotSlots>,
}

impl PublicationCache {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: std::sync::Mutex::new(SnapshotSlots::new()),
        }
    }
}

impl Default for PublicationCache {
    fn default() -> Self {
        Self::new()
    }
}

/// What every plan of one publication shares: the planner's index, each node's write-set facts and every node key.
#[derive(Debug)]
pub(crate) struct CachedPublication {
    pub(crate) prepared: std::sync::Arc<dyn PreparedPublication>,
    pub(crate) writers: BTreeMap<String, WriterNode>,
    pub(crate) node_keys: BTreeSet<String>,
}

/// Source inspection returns a node's SQL or Python source and its file, never execution artifacts or other node metadata.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NodeSql {
    pub snapshot_id: Uuid,
    pub node_key: String,
    pub raw_sql: Option<String>,
    pub compiled_sql: Option<String>,
    /// The whole Python file of a Python node, such as an asset, loader or Python function.
    #[serde(default)]
    pub python_source: Option<String>,
    /// The node's file, relative to the project.
    #[serde(default)]
    pub path: Option<String>,
    /// Each placed column's defining expression as a `[start, end)` byte range of `compiled_sql`.
    #[serde(default)]
    pub expression_ranges: BTreeMap<String, [usize; 2]>,
}

/// The project's variables as a location publishes them for its target: who sets each and which nodes read it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PublishedVariables {
    /// The project's `[vars]` values, declared defaults included.
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
    /// What each `[vars.<name>]` table declares besides its default.
    #[serde(default)]
    pub declarations: BTreeMap<String, VariableDeclaration>,
    /// The target's `[targets.<name>.vars]` values, with the location's `sqlbuild_local.toml` vars over them.
    #[serde(default)]
    pub target_values: BTreeMap<String, Value>,
    /// The nodes whose SQL reads each name as `@@name`.
    #[serde(default)]
    pub readers: BTreeMap<String, BTreeSet<String>>,
    /// The Python nodes that may read any variable through `ctx.vars`.
    #[serde(default)]
    pub python_readers: BTreeSet<String>,
}

/// A `[vars.<name>]` table's description and allowed values.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VariableDeclaration {
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub allowed: Option<Vec<Value>>,
}

/// A location's successful compile for one target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SnapshotInput {
    pub location_id: Uuid,
    pub target: String,
    pub generation: i64,
    pub git_revision: Option<String>,
    pub git_dirty: bool,
    pub git_author: Option<String>,
    pub image_id: Option<String>,
    pub environment_hash: String,
    pub sqb_version: String,
    pub nodes: BTreeMap<String, SnapshotNode>,
    pub documents: BTreeMap<String, Value>,
}

/// Immutable publication metadata. Generations increase independently per location and target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SnapshotRecord {
    pub snapshot_id: Uuid,
    pub location_id: Uuid,
    pub target: String,
    pub generation: i64,
    pub manifest_digest: String,
    pub published_at: DateTime<Utc>,
}

/// Node-level changes do not duplicate unchanged definitions or source text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SnapshotChange {
    pub change_kind: String,
    pub subject_key: String,
    pub before_hash: Option<String>,
    pub after_hash: Option<String>,
}

/// The current successful snapshot, read with a consistent generation and change set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CurrentSnapshot {
    pub record: SnapshotRecord,
    pub nodes: BTreeMap<String, SnapshotNode>,
    pub documents: BTreeMap<String, Value>,
    pub changes: Vec<SnapshotChange>,
}

/// Canonical identity is shared by publication and worker verification; only publication compresses.
#[derive(Debug)]
pub(crate) struct NodeContent<'a> {
    pub(crate) definition: Vec<u8>,
    pub(crate) sources: BTreeMap<&'static str, (String, &'a str)>,
}

/// What a published node contributes to a write set, without the rest of its definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WriterNode {
    pub(crate) kind: String,
    /// The `source:` keys among the node's compiled `deps`.
    pub(crate) source_deps: Vec<String>,
    /// The keys the definition lists in `loads`; snapshots published before it have none.
    pub(crate) loads: Vec<String>,
    /// A source with a non-null loader, which a loading build writes.
    pub(crate) managed: bool,
}

#[derive(Debug)]
pub(crate) struct PreparedNode {
    pub(crate) kind: String,
    pub(crate) hash: String,
    pub(crate) definition: Vec<u8>,
    pub(crate) sources: BTreeMap<&'static str, (String, Vec<u8>)>,
}

#[derive(Debug)]
pub(crate) struct PreparedSnapshot {
    pub(crate) nodes: BTreeMap<String, PreparedNode>,
    pub(crate) hashes: BTreeMap<String, String>,
    pub(crate) documents: BTreeMap<String, (String, Vec<u8>)>,
    pub(crate) manifest_digest: String,
}

/// Installation configuration: how many recent publications to keep per location and target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotRetention {
    count: u16,
}

impl SnapshotRetention {
    pub fn count(count: u16) -> Result<Self, crate::store::errors::ControlError> {
        if count == 0 {
            return Err(crate::store::errors::ControlError::Invalid(
                "snapshot retention must keep at least one snapshot".into(),
            ));
        }
        Ok(Self { count })
    }

    pub(crate) fn kept(self) -> i64 {
        i64::from(self.count)
    }

    pub(crate) fn kept_count(self) -> u16 {
        self.count
    }
}

impl Default for SnapshotRetention {
    fn default() -> Self {
        Self {
            count: crate::snapshots::constants::DEFAULT_SNAPSHOT_RETENTION_COUNT,
        }
    }
}

/// One publication as people browse it: its commit, environment and changed definitions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct PublishedSnapshot {
    pub snapshot_id: Uuid,
    pub generation: i64,
    pub git_revision: Option<String>,
    pub git_dirty: bool,
    pub git_author: Option<String>,
    /// Digest of the lock file, Python and `sqb` versions; a change means dependencies changed.
    pub environment_hash: String,
    pub sqb_version: String,
    pub published_at: DateTime<Utc>,
    /// Added, changed and removed nodes and roles, in publication order.
    pub changes: Vec<PublishedChange>,
    /// The target's non-secret connection settings; null when the location published none.
    pub connection: Option<ConnectionDetails>,
}

/// A target with a current publication, at a location that isn't archived.
#[derive(Debug)]
pub(crate) struct CurrentTarget {
    pub(crate) location_id: Uuid,
    pub(crate) name: String,
    pub(crate) target: String,
    pub(crate) snapshot_id: Uuid,
    /// The adapter its publication's connection names; none when it published no connection.
    pub(crate) adapter: Option<String>,
}

/// A target's connection settings as its location publishes them: names only, never a secret.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ConnectionDetails {
    /// The adapter, such as `snowflake`, `postgres` or `duckdb`.
    pub adapter: String,
    pub account: Option<String>,
    /// The server host, or for a file database its path.
    pub host: Option<String>,
    pub user: Option<String>,
    pub role: Option<String>,
    pub warehouse: Option<String>,
    /// The database the connection opens by default.
    pub database: Option<String>,
    /// How the location signs in, by name only, such as `key_pair`, `password` or `oauth`.
    pub auth_method: Option<String>,
    /// Each command group's effective warehouse and its source, then each job's own; empty without session warehouses.
    #[serde(default)]
    pub warehouses: Vec<EffectiveWarehouse>,
    /// The target's warehouse names and the warehouse each means, such as `large` for `LARGE_WH`; empty without session warehouses.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
}

/// What set a warehouse: the target, the connection, a job, a run's `--warehouse`, or nothing (the user's default).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WarehouseOrigin {
    Target,
    Connection,
    Job,
    Request,
    Default,
}

/// One warehouse a target's commands connect with, and where it was set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct EffectiveWarehouse {
    /// The command group: `build`, `query` or `sync`; a job's own warehouse is in `build`.
    pub group: String,
    /// The job whose nodes run on it; null for the whole group.
    pub job: Option<String>,
    /// Null when nothing sets one and the user's default warehouse applies.
    pub warehouse: Option<String>,
    /// The target's name for it, such as `large`; null when the connection sets it or a publication predates names.
    #[serde(default)]
    pub name: Option<String>,
    pub origin: WarehouseOrigin,
    /// The setting, such as `sqlbuild_project.toml [targets.prod] build_warehouse = "transform"`.
    pub setting: Option<String>,
    /// The environment variables the setting names directly with `ENV:`, such as `SNOWFLAKE_WAREHOUSE`; not through a var.
    pub environment: Vec<String>,
}

/// A changed subject, such as `model:orders`, or `role:analyst` (`role:` for those who can't assign roles).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PublishedChange {
    pub change_kind: String,
    pub subject_key: String,
    /// A changed node whose source text is the same and whose compiled SQL differs, as through a macro or variable.
    #[serde(default)]
    pub compiled_only: bool,
    /// What changed in a changed node's own source or config, such as `SQL and config changed`; absent when neither did.
    #[serde(default)]
    pub detail: Option<String>,
    /// A changed node's columns added, removed or retyped since the previous publication, as its definition lists them.
    #[serde(default)]
    pub columns: Vec<ColumnChange>,
}

/// One column of a changed node: `added`, `removed` or `changed`, with its type or its type change as `detail`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ColumnChange {
    pub name: String,
    pub change_kind: String,
    pub detail: String,
}

/// The project's variables on a target, as the Plan page offers them after `--vars`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SelectionVariables {
    /// The publication described; `None` before the first one.
    pub snapshot_id: Option<Uuid>,
    /// Python nodes that may read any variable through `ctx.vars`.
    pub any_readers: usize,
    /// By name.
    pub variables: Vec<SelectionVariable>,
}

/// One variable: what declares it, each value set for it, and how many SQL nodes read it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SelectionVariable {
    pub name: String,
    /// The project's `[vars]` names it; false for one only a target or job sets, or SQL reads.
    pub declared: bool,
    pub description: Option<String>,
    /// The only values it takes, when its declaration lists them; withheld like a value.
    pub allowed: Option<Vec<Value>>,
    pub project_default: Option<Value>,
    /// Its value on this target, which overrides the project's; the location's `sqlbuild_local.toml` vars included.
    pub target_value: Option<Value>,
    /// The jobs whose settings set it.
    pub jobs: Vec<JobVariableValue>,
    /// SQL nodes that read `@@name`.
    pub read_by: usize,
}

/// A job's own value for a variable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct JobVariableValue {
    pub job: String,
    pub value: Value,
}
