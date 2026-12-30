//! Existing warehouse state rows, with their physical state-table provenance.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use sqlbuild_core::constants::{
    AUDIT_RESULTS_TABLE_NAME, COLUMN_MIGRATION_TABLE_NAME, CONSUMPTION_TABLE_NAME,
    FINGERPRINT_TABLE_NAME, JANITOR_EVENTS_TABLE_NAME, MICROBATCH_TABLE_NAME, MIGRATION_TABLE_NAME,
    NODE_RESULTS_TABLE_NAME, OBSERVATIONS_TABLE_NAME, OLD_NAME_VIEW_TABLE_NAME,
    RESOURCE_COSTS_TABLE_NAME, SOURCE_FRESHNESS_TABLE_NAME,
};

use crate::warehouse_metadata::constants::{
    DEFAULT_POSTGRES_STATE_HISTORY_VERSIONS, DEFAULT_SQLITE_STATE_HISTORY_VERSIONS,
    DEFAULT_STATISTICS_RETENTION_DAYS,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Preserve observations, not an inferred latest version, age status or run outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseFreshnessRecord {
    pub event_id: Option<String>,
    pub state_database: Option<String>,
    pub state_schema: String,
    pub source_name: String,
    pub target_database: Option<String>,
    pub target_schema: Option<String>,
    pub target_name: Option<String>,
    pub run_id: String,
    pub strategy: String,
    pub value_kind: String,
    pub data_version: Option<String>,
    pub data_version_hash: String,
    pub observed_at: DateTime<Utc>,
}

/// Preserve the warehouse representation, including text-encoded measurements and booleans.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseAuditRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub result_id: String,
    pub schema_version: i64,
    pub occurred_at: DateTime<Utc>,
    pub invocation_id: String,
    pub run_id: String,
    pub audit_name: String,
    pub audit_definition_name: String,
    pub audit_description: Option<String>,
    pub binding_key: String,
    pub definition_fingerprint: String,
    pub execution_fingerprint: String,
    pub evaluation_mode: String,
    pub run_scope_phase: String,
    pub attachment_kind: String,
    pub attached_target_kind: Option<String>,
    pub attached_target_name: Option<String>,
    pub attached_column_name: Option<String>,
    pub target_database: Option<String>,
    pub target_schema: Option<String>,
    pub target_name: Option<String>,
    pub severity: String,
    pub outcome: String,
    pub execution_error: Option<String>,
    pub violation_count: Option<i64>,
    pub measured_value: Option<String>,
    pub sample_count: Option<i64>,
    pub sample_unit: Option<String>,
    pub minimum_samples: Option<i64>,
    pub thresholds_json: Option<String>,
    pub evidence_json: Option<String>,
    pub evidence_count: Option<i64>,
    pub evidence_truncated: Option<String>,
    pub evidence_error: Option<String>,
    pub measurement_sql: Option<String>,
    pub evidence_sql: Option<String>,
    pub executed_sql: Option<String>,
    pub sql_digest: Option<String>,
    pub metadata_json: Option<String>,
    pub reused: String,
    pub audit_meta_json: Option<String>,
}

/// Warehouse cleanup facts do not authorize control-plane deletion or run process recovery.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseJanitorRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub event_id: String,
    pub schema_version: i64,
    pub event_type: String,
    pub occurred_at: DateTime<Utc>,
    pub run_id: String,
    pub relation_database: Option<String>,
    pub relation_schema: String,
    pub relation_type: Option<String>,
    pub original_name: Option<String>,
    pub original_qualified_name: Option<String>,
    pub archive_name: String,
    pub archive_qualified_name: String,
    pub archived_at: DateTime<Utc>,
}

/// Model-move history is evidence, not authority to migrate a warehouse relation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseMigrationRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub event_id: String,
    pub target_name: Option<String>,
    pub origin_model: Option<String>,
    pub origin_database: Option<String>,
    pub origin_schema: Option<String>,
    pub origin_name: String,
    pub destination_model: String,
    pub destination_database: Option<String>,
    pub destination_schema: String,
    pub destination_name: String,
    pub origin_version_hash: String,
    pub discovery: String,
    pub decision: String,
    pub run_id: String,
    pub created_at: DateTime<Utc>,
}

/// Preserve nullable compatibility-view facts without projecting live warehouse existence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseOldNameRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub event_id: String,
    pub target_name: Option<String>,
    pub event_type: String,
    pub migration_event_id: String,
    pub destination_model: String,
    pub old_database: Option<String>,
    pub old_schema: Option<String>,
    pub old_name: String,
    pub new_database: Option<String>,
    pub new_schema: String,
    pub new_name: String,
    pub view_retention: Option<String>,
    pub archive_name: Option<String>,
    pub column_aliases: Option<String>,
    pub grants_copied: Option<String>,
    pub view_sql: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub drop_reason: Option<String>,
    pub run_id: String,
    pub created_at: DateTime<Utc>,
}

/// Immutable coordination evidence, never authority to execute or mark a batch complete.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseMicrobatchRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub event_id: String,
    pub record_type: String,
    pub scope_kind: String,
    pub scope_key: String,
    pub model_name: String,
    pub target_database: Option<String>,
    pub target_schema: Option<String>,
    pub target_name: String,
    pub physical_generation_id: String,
    pub origin_run_id: String,
    pub origin_run_started_at: Option<DateTime<Utc>>,
    pub execution_run_id: String,
    pub execution_run_started_at: Option<DateTime<Utc>>,
    pub run_type: String,
    pub completion_type: Option<String>,
    pub run_start: String,
    pub run_end: String,
    pub partition_start: Option<String>,
    pub partition_end: Option<String>,
    pub batch_size: String,
    pub cursor_column: String,
    pub cursor_type: String,
    pub cursor_grain: Option<String>,
    pub model_version_hash: Option<String>,
    pub definition_hash: Option<String>,
    pub fingerprint_status: String,
    pub replay_requirement_id: Option<String>,
    pub required_model_version_hash: Option<String>,
    pub previous_model_version_hash: Option<String>,
    pub replay_policy: Option<String>,
    pub rows_affected: Option<i64>,
    pub completed_at: Option<DateTime<Utc>>,
    pub coverage_source: Option<String>,
    pub observed_row_count: Option<i64>,
    pub observed_at: Option<DateTime<Utc>>,
    pub synthetic_reason: Option<String>,
    pub unaccounted_policy: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Physical namespace of SQLBuild's source-freshness state table, never a source query.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(deny_unknown_fields)]
pub struct WarehouseStateLocation {
    pub database: Option<String>,
    pub schema: String,
}

/// Column renames a model migration decided; only the event identity and time are required.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseColumnMigrationRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub event_id: String,
    pub target_name: Option<String>,
    pub model_name: Option<String>,
    pub relation_database: Option<String>,
    pub relation_schema: Option<String>,
    pub relation_name: Option<String>,
    pub origin_column: Option<String>,
    pub destination_column: Option<String>,
    pub discovery: Option<String>,
    pub decision: Option<String>,
    pub run_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// One node's recorded outcome in one run, with its encoded payloads kept as written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseNodeResultRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub node_type: Option<String>,
    pub node_name: Option<String>,
    pub target_database: Option<String>,
    pub target_schema: Option<String>,
    pub target_name: Option<String>,
    pub run_id: Option<String>,
    pub status: Option<String>,
    pub payload_json_b64: Option<String>,
    pub metadata_json_b64: Option<String>,
    pub error_message: Option<String>,
    pub materialized: Option<String>,
    pub ts: DateTime<Utc>,
}

/// One input version an execution consumed, or the row marking that the execution started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseConsumptionRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub execution_id: Option<String>,
    pub phase: Option<String>,
    pub run_id: Option<String>,
    pub node_type: Option<String>,
    pub node_name: Option<String>,
    pub target_database: Option<String>,
    pub target_schema: Option<String>,
    pub target_name: Option<String>,
    pub version_hash: Option<String>,
    pub input_count: Option<i64>,
    pub input_kind: Option<String>,
    pub input_name: Option<String>,
    pub input_version: Option<String>,
    pub recorded_at: DateTime<Utc>,
}

/// A display-only value a build observed, such as a cursor `MAX`; planning never reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseObservationRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub observation_id: String,
    pub kind: String,
    pub node: String,
    pub cursor_type: Option<String>,
    pub value: String,
    pub run_id: String,
    pub observed_at: DateTime<Utc>,
}

/// One estimated query cost observation of a run, resource and warehouse; refreshes append.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseResourceCostRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub observation_id: String,
    pub run_id: String,
    pub orchestration_run_id: Option<String>,
    pub attempt: i64,
    pub resource_type: String,
    pub resource_name: String,
    pub warehouse_name: String,
    pub warehouse_size: String,
    pub warehouse_type: Option<String>,
    pub cluster_number: Option<i64>,
    pub query_count: i64,
    pub attributed_seconds: String,
    pub bytes_scanned: i64,
    pub estimated_credits: String,
    pub estimated_usd: Option<String>,
    /// The price per credit `estimated_usd` used; None on rows recorded before prices were.
    #[serde(default)]
    pub usd_per_credit: Option<String>,
    /// `config`, `rate_sheet` or `list_price` (an estimate); None on rows recorded before prices were.
    #[serde(default)]
    pub usd_per_credit_source: Option<String>,
    pub status: String,
    pub statements_expected: i64,
    pub statements_observed: i64,
    pub limitations: String,
    pub target_name: Option<String>,
    pub run_started_at: DateTime<Utc>,
    pub run_completed_at: DateTime<Utc>,
    pub observed_at: DateTime<Utc>,
}

/// Catalog observations require full scans; only immutable history supports a watermark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WarehouseHistoryKind {
    Fingerprints,
    SourceFreshness,
    AuditResults,
    JanitorEvents,
    Migrations,
    OldNameViews,
    Microbatches,
    ColumnMigrations,
    NodeResults,
    Consumption,
    Observations,
    ResourceCosts,
    Catalog,
    Statistics,
}

impl WarehouseHistoryKind {
    /// Catalog and statistics stay last: a failed statistics read rewinds one kind, to catalog.
    pub const ALL: [Self; 14] = [
        Self::Fingerprints,
        Self::SourceFreshness,
        Self::AuditResults,
        Self::JanitorEvents,
        Self::Migrations,
        Self::OldNameViews,
        Self::Microbatches,
        Self::ColumnMigrations,
        Self::NodeResults,
        Self::Consumption,
        Self::Observations,
        Self::ResourceCosts,
        Self::Catalog,
        Self::Statistics,
    ];

    /// Wire name, control-store mirror table and warehouse state table of each kind.
    const fn names(self) -> (&'static str, &'static str, Option<&'static str>) {
        match self {
            Self::Fingerprints => (
                "fingerprints",
                "sqb_warehouse_fingerprints",
                Some(FINGERPRINT_TABLE_NAME),
            ),
            Self::SourceFreshness => (
                "source_freshness",
                "sqb_warehouse_freshness",
                Some(SOURCE_FRESHNESS_TABLE_NAME),
            ),
            Self::AuditResults => (
                "audit_results",
                "sqb_warehouse_audit_results",
                Some(AUDIT_RESULTS_TABLE_NAME),
            ),
            Self::JanitorEvents => (
                "janitor_events",
                "sqb_warehouse_janitor_events",
                Some(JANITOR_EVENTS_TABLE_NAME),
            ),
            Self::Migrations => (
                "migrations",
                "sqb_warehouse_migrations",
                Some(MIGRATION_TABLE_NAME),
            ),
            Self::OldNameViews => (
                "old_name_views",
                "sqb_warehouse_old_name_views",
                Some(OLD_NAME_VIEW_TABLE_NAME),
            ),
            Self::Microbatches => (
                "microbatches",
                "sqb_warehouse_microbatches",
                Some(MICROBATCH_TABLE_NAME),
            ),
            Self::ColumnMigrations => (
                "column_migrations",
                "sqb_warehouse_column_migrations",
                Some(COLUMN_MIGRATION_TABLE_NAME),
            ),
            Self::NodeResults => (
                "node_results",
                "sqb_warehouse_node_results",
                Some(NODE_RESULTS_TABLE_NAME),
            ),
            Self::Consumption => (
                "consumption",
                "sqb_warehouse_consumption",
                Some(CONSUMPTION_TABLE_NAME),
            ),
            Self::Observations => (
                "observations",
                "sqb_warehouse_observations",
                Some(OBSERVATIONS_TABLE_NAME),
            ),
            Self::ResourceCosts => (
                "resource_costs",
                "sqb_warehouse_resource_costs",
                Some(RESOURCE_COSTS_TABLE_NAME),
            ),
            Self::Catalog => ("catalog", "sqb_warehouse_catalog", None),
            Self::Statistics => ("statistics", "sqb_warehouse_statistics", None),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.names().0
    }

    /// The state table a kind mirrors; catalog and statistics read the warehouse catalog instead.
    #[must_use]
    pub const fn source_table(self) -> Option<&'static str> {
        self.names().2
    }

    #[must_use]
    pub const fn mirror_table(self) -> &'static str {
        self.names().1
    }

    /// Two builds refreshing one run's cost estimate at once write the same source id and the warehouse's latest row is current, so cost mirrors keep the latest row; every other kind keeps the earliest.
    #[must_use]
    pub const fn mirror_keeps_latest(self) -> bool {
        matches!(self, Self::ResourceCosts)
    }
}

/// Derive progress from committed mirror rows, scoped to the active physical reader.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseWatermarkRead {
    pub session_id: Uuid,
    pub generation: i64,
    pub location: WarehouseStateLocation,
    pub kind: WarehouseHistoryKind,
}

/// A registered reader asks which record hashes the mirror of one state table holds, in hash order after `after`, so a reconcile uploads only records the server lacks.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseRecordHashRead {
    pub session_id: Uuid,
    pub generation: i64,
    pub location: WarehouseStateLocation,
    pub kind: WarehouseHistoryKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// One page of the record hashes a state table's mirror holds; `next` continues the read while more remain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseRecordHashes {
    pub hashes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// After a complete read of one state table, the hashes it no longer holds: the server removes those rows and any row of the table that still has no hash, which the read would have uploaded had it still been there.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseRecordRemoval {
    pub session_id: Uuid,
    pub generation: i64,
    pub location: WarehouseStateLocation,
    pub kind: WarehouseHistoryKind,
    pub hashes: Vec<String>,
    /// The reconciling read's scan: a row its pages delivered stays, whatever hash it holds.
    pub scan_id: Uuid,
}

/// A registered reader asks for the change tokens its target's state tables had after their last complete reads, so a restarted location still skips tables that haven't changed.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseScanTokenRead {
    pub session_id: Uuid,
    pub generation: i64,
}

/// One state table's change token after its last complete read, and what that read left in the mirror.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseScanToken {
    pub location: WarehouseStateLocation,
    pub kind: WarehouseHistoryKind,
    pub recorded: WarehouseScanTokenState,
}

/// The change tokens of a target's state tables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseScanTokens {
    pub tokens: Vec<WarehouseScanToken>,
}

/// After a complete read of one state table, its change token; `None` when the read gave none, which forgets the table's token.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseScanTokenSave {
    pub session_id: Uuid,
    pub generation: i64,
    pub location: WarehouseStateLocation,
    pub kind: WarehouseHistoryKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded: Option<WarehouseScanTokenState>,
}

/// What a location records of a state table after a complete read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseScanTokenState {
    pub token: String,
    /// The read reconciled, so the mirror then held exactly the table's rows.
    pub reconciled: bool,
    /// The read delivered rows or read on top of mirrored rows, so an empty mirror lost rows.
    pub delivered: bool,
    /// The kind's mirrored row count the server reported after the read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<u64>,
}

/// A registered reader asks whether a run ended since its last synchronization began.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseSyncDueRead {
    pub session_id: Uuid,
    pub generation: i64,
}

/// Both times come from the server clock, so the reader compares them without clock skew.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseSyncDue {
    pub runs_ended_at: Option<DateTime<Utc>>,
    pub now: DateTime<Utc>,
    /// The newest versions per node or check a full read of state history needs to deliver.
    pub state_history_versions: u16,
}

/// A location asks for the mirrored copy a plan preview plans from, as its fenced reader.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewCopyRead {
    pub session_id: Uuid,
    pub generation: i64,
    /// Whether the copy carries consumption history.
    #[serde(default)]
    pub consumption: bool,
    /// The mirror version of the copy the location holds; an unchanged mirror returns no records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_version: Option<String>,
    /// Whether the copy carries recorded model moves and old-name view history; sent only when set, as older servers reject it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub migrations: bool,
}

/// The newest successful build of a node, which a `cursor_max` observation must come from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewLatestRun {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub node_type: String,
    pub node_name: String,
    pub run_id: String,
}

/// One state table's newest clean sync in one schema, from location health.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct CleanSync {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub state_table: String,
    pub synced_at: DateTime<Utc>,
}

/// What the mirror knows as of `synced_at`; `None` when a required table never synced cleanly.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewCopy {
    pub synced_at: Option<DateTime<Utc>>,
    pub relations: Vec<WarehouseCatalogRecord>,
    pub fingerprints: Vec<WarehouseFingerprintRecord>,
    pub latest_runs: Vec<PreviewLatestRun>,
    pub observations: Vec<WarehouseObservationRecord>,
    /// Every mirrored consumption row when asked for; omitted otherwise, as older locations reject it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consumption: Vec<WarehouseConsumptionRecord>,
    /// Every mirrored model move when asked for; omitted otherwise, as older locations reject it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migrations: Option<Vec<WarehouseMigrationRecord>>,
    /// Every mirrored old-name view step when moves are asked for; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_name_views: Option<Vec<WarehouseOldNameRecord>>,
    /// The mirror version these records were read at.
    pub version: String,
    /// Set when the mirror is still at the read's known version: the records are left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unchanged: bool,
}

/// Private interpreter input; cursor values are data and receive adapter literal rendering.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceFreshnessRead {
    pub location: WarehouseStateLocation,
    pub after: Option<[Option<String>; 11]>,
    /// Inclusive time bound, held fixed across pages; independent of the row-key cursor.
    pub observed_since: Option<DateTime<Utc>>,
    pub limit: Option<usize>,
    /// The table's change token after the last complete read; an equal token skips this read.
    #[serde(default)]
    pub unchanged_token: Option<String>,
}

/// Fingerprints remain history here; latest-row selection belongs to the existing planner reader.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseFingerprintRecord {
    pub event_id: Option<String>,
    pub state_database: Option<String>,
    pub state_schema: String,
    pub node_type: String,
    pub node_name: String,
    pub target_database: Option<String>,
    pub target_schema: Option<String>,
    pub target_name: Option<String>,
    pub run_id: String,
    pub definition_hash: String,
    pub version_hash: String,
    pub schema_fingerprint: String,
    pub definition: String,
    pub metadata_json: String,
    pub ts: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseMirrorCursor {
    pub observed_at: DateTime<Utc>,
    pub event_id: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WarehouseSyncResponse {
    pub applied: bool,
    /// Records the server mirrors of this table for the target, counted after a read's last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrored_records: Option<u64>,
}

/// One bounded page of one state table from the registered reader of a published generation.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MetadataBatch {
    pub kind: WarehouseHistoryKind,
    pub session_id: Uuid,
    pub generation: i64,
    #[schema(value_type = Vec<Object>)]
    pub records: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan: Option<MetadataScan>,
    /// The table's read ends with this page, so the reply counts the records mirrored of it.
    #[serde(default)]
    pub last_page: bool,
}

/// A full scan's complete page removes the namespace's rows that the scan neither delivered nor skipped as unreadable.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MetadataScan {
    pub scan_id: Uuid,
    pub location: WarehouseStateLocation,
    pub complete: bool,
    /// Catalog relations the scan listed but couldn't read so far; a complete scan keeps their mirrored rows unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_relations: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FingerprintRead {
    pub location: WarehouseStateLocation,
    /// The previous page's last key: every column but the encoded definition and metadata, then the event ID.
    pub after: Option<[Option<String>; 11]>,
    pub observed_since: Option<DateTime<Utc>>,
    pub limit: Option<usize>,
    /// The table's change token after the last complete read; an equal token skips this read.
    #[serde(default)]
    pub unchanged_token: Option<String>,
    /// A full read delivers only each node's newest builds; incremental reads ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newest_versions: Option<u16>,
}

/// Node results carry no event identity, so the cursor holds the row's identity columns.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeResultsRead {
    pub location: WarehouseStateLocation,
    pub after: Option<[Option<String>; 9]>,
    pub observed_since: Option<DateTime<Utc>>,
    pub limit: Option<usize>,
    /// The table's change token after the last complete read; an equal token skips this read.
    #[serde(default)]
    pub unchanged_token: Option<String>,
}

/// Consumption rows carry no event identity, so the cursor holds the row's identity columns.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumptionRead {
    pub location: WarehouseStateLocation,
    pub after: Option<[Option<String>; 7]>,
    pub observed_since: Option<DateTime<Utc>>,
    pub limit: Option<usize>,
    /// The table's change token after the last complete read; an equal token skips this read.
    #[serde(default)]
    pub unchanged_token: Option<String>,
}

/// Stable event identities and timestamps order observations without comparing their payloads.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateEventsRead {
    pub location: WarehouseStateLocation,
    pub after: Option<[Option<String>; 3]>,
    pub observed_since: Option<DateTime<Utc>>,
    pub limit: Option<usize>,
    /// The table's change token after the last complete read; an equal token skips this read.
    #[serde(default)]
    pub unchanged_token: Option<String>,
    /// A full read of check results delivers only each check's newest; other tables ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newest_versions: Option<u16>,
}

/// The private interpreter accepts only known state tables, never arbitrary SQL.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarehouseHistoryRead {
    SourceFreshness(SourceFreshnessRead),
    Fingerprints(FingerprintRead),
    AuditResults(StateEventsRead),
    JanitorEvents(StateEventsRead),
    Migrations(StateEventsRead),
    OldNameViews(StateEventsRead),
    Microbatches(StateEventsRead),
    ColumnMigrations(StateEventsRead),
    NodeResults(NodeResultsRead),
    Consumption(ConsumptionRead),
    Observations(StateEventsRead),
    ResourceCosts(StateEventsRead),
    Catalog(CatalogRead),
    Statistics(StatisticsRead),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WarehouseHistoryRecord {
    SourceFreshness(WarehouseFreshnessRecord),
    Fingerprint(WarehouseFingerprintRecord),
    AuditResult(Box<WarehouseAuditRecord>),
    JanitorEvent(WarehouseJanitorRecord),
    Migration(Box<WarehouseMigrationRecord>),
    OldNameView(Box<WarehouseOldNameRecord>),
    Microbatch(Box<WarehouseMicrobatchRecord>),
    ColumnMigration(Box<WarehouseColumnMigrationRecord>),
    NodeResult(Box<WarehouseNodeResultRecord>),
    Consumption(Box<WarehouseConsumptionRecord>),
    Observation(Box<WarehouseObservationRecord>),
    ResourceCost(Box<WarehouseResourceCostRecord>),
    Catalog(WarehouseCatalogRecord),
    Statistics(WarehouseStatisticsRecord),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WarehouseHistoryPage {
    pub records: Vec<WarehouseHistoryRecord>,
    pub next_after: Option<Vec<Option<String>>>,
    /// The table's change token, read before a scan's first page where the warehouse offers one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_token: Option<String>,
    /// The token still equals the request's: nothing was read and nothing is delivered.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unchanged: bool,
    /// Catalog relations listed but unreadable by the time their columns were read; read again next sync.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_relations: Vec<String>,
    /// A build's work relations listed beside the relation they are named after, left out of the catalog.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub work_relations: Vec<String>,
}

/// A location runtime's failed history read: its redacted error, and whether a smaller page could succeed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WarehouseHistoryFailure {
    pub reason: String,
    /// The read ran out of memory or time, so a smaller page may succeed; any other error repeats.
    pub page_size: bool,
    /// The reader never reached the warehouse, such as a host that doesn't resolve, so no billed compute ran.
    #[serde(default)]
    pub connection: bool,
}

/// A dynamic model a completed sync resumed: the run whose hold expired, and its dotted relation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResumedHold {
    pub run_id: String,
    pub relation: String,
}

/// One state location a completed sync resumes holds in, and its pause table's token when the last pass left no hold open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicResumeLocation {
    pub location: WarehouseStateLocation,
    /// A pause table whose change token still equals this is not read, so a quiet sync wakes no compute.
    pub quiet_token: Option<String>,
}

/// The holds a pass closed, each location it resumed in with its new quiet token, and its failures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicResumed {
    pub holds: Vec<ResumedHold>,
    pub quiet_tokens: Vec<DynamicResumeLocation>,
    /// Each hold or location the pass could not resume, with the warehouse's error.
    pub failures: Vec<String>,
}

/// A location runtime's reply to a dynamic resume: what it closed, or its redacted error.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DynamicResumeReply {
    Resumed(DynamicResumed),
    Failed(String),
}

/// Typed import columns are selected by code, never from location-supplied field names.
#[derive(Debug)]
pub(crate) struct StateEventImport {
    pub source_id: String,
    pub location: WarehouseStateLocation,
    pub observed_at: DateTime<Utc>,
    pub columns: Vec<(&'static str, dagnet_store::store::models::Parameter)>,
    pub record_json: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseCatalogColumn {
    pub name: String,
    pub data_type: String,
}

/// One mirrored relation and the time the catalog scan that recorded it observed it.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncedCatalogRelation {
    pub record: WarehouseCatalogRecord,
    pub observed_at: DateTime<Utc>,
}

/// Physical identity and ordered columns come from the adapter catalog, not fingerprints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseCatalogRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub name: String,
    pub relation_type: String,
    /// The relation's columns in order; `None` when the sync did not read them: a work relation, or a relation whose columns the adapter can't read.
    pub columns: Option<Vec<WarehouseCatalogColumn>>,
    /// A build's work relation, an archive or a query-diff artifact: listed for the janitor's plan, never planned from.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub work_relation: bool,
    /// When the warehouse created the relation, where its listing says so without another read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
    /// When the warehouse last altered the relation, where its listing says so without another read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_altered_at: Option<DateTime<Utc>>,
    /// For an old-name view not yet dropped, whether it is still the view SQLBuild defined there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still_ours: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogRead {
    pub location: WarehouseStateLocation,
    pub after: Option<[Option<String>; 1]>,
    /// Catalog reads reject watermarks; the shared reader envelope supplies null.
    pub observed_since: Option<DateTime<Utc>>,
    pub limit: Option<usize>,
    /// The recorded history of the old-name views in this namespace, whose views the read checks are still ours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility_views: Option<CompatibilityViews>,
}

/// The old-name views a namespace holds, asked for before its catalog page is read.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CompatibilityViewsRead {
    pub session_id: Uuid,
    pub generation: i64,
    pub location: WarehouseStateLocation,
}

/// The mirrored history of every old-name view at a name in one namespace: its steps and the moves they belong to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CompatibilityViews {
    pub migrations: Vec<WarehouseMigrationRecord>,
    pub old_name_views: Vec<WarehouseOldNameRecord>,
}

/// Read one exact physical namespace; an omitted database means SQL NULL, never a wildcard.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogQuery {
    pub database: Option<String>,
    pub schema: String,
    pub after_observed_at: Option<DateTime<Utc>>,
    pub after_event_id: Option<Uuid>,
    pub limit: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogObservation {
    pub event_id: Uuid,
    pub observed_at: DateTime<Utc>,
    pub record: WarehouseCatalogRecord,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogPage {
    pub records: Vec<CatalogObservation>,
    pub next_after: Option<WarehouseMirrorCursor>,
}

/// Exact node and physical destination, not a selector; omitted namespace values match SQL NULL.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FingerprintQuery {
    pub node_type: String,
    pub node_name: String,
    pub database: Option<String>,
    pub schema: Option<String>,
    pub name: Option<String>,
}

/// Build evidence only: no SQL, arbitrary metadata, or inference about live relation existence.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FingerprintObservation {
    pub event_id: Uuid,
    pub observed_at: DateTime<Utc>,
    pub source_event_id: String,
    pub run_id: String,
    pub definition_hash: String,
    pub version_hash: String,
    pub schema_fingerprint: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeStatusQuery {
    pub node_key: String,
}

/// Observed physical evidence is not a live warehouse-existence guarantee.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PhysicalEvidence {
    Observed { observation: CatalogObservation },
    Unavailable { reason: String },
}

/// Local definition identity only, not upstream data or graph currency.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum DefinitionEvidence {
    Matched {
        local_hash: String,
    },
    Changed {
        current_local_hash: String,
        recorded_local_hash: String,
    },
    Unavailable {
        reason: String,
        current_local_hash: Option<String>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SourceDataStatus {
    Unknown { reason: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NodeStatus {
    pub snapshot_id: Uuid,
    pub node_key: String,
    pub physical: PhysicalEvidence,
    pub definition: DefinitionEvidence,
    pub build: Option<FingerprintObservation>,
    pub source_data: SourceDataStatus,
    /// The columns the current snapshot declares or, for a model, infers, with their declared descriptions.
    #[serde(default)]
    pub declared_columns: Vec<DeclaredColumn>,
    /// A model's own description, kept out of its definition so it changes no node hash; a source's comes with its catalog entry instead.
    #[serde(default)]
    pub description: Option<String>,
}

/// A column as the snapshot knows it; `data_type` is absent when neither declared nor inferred.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DeclaredColumn {
    pub name: String,
    pub data_type: Option<String>,
    pub description: Option<String>,
}

/// A metadata estimate at collection time, never evidence of source-data currency.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WarehouseStatisticsRecord {
    pub state_database: Option<String>,
    pub state_schema: String,
    pub name: String,
    pub observed_at: DateTime<Utc>,
    pub row_count: Option<u64>,
    pub detail: Option<String>,
    pub byte_count: Option<u64>,
    pub byte_count_basis: Option<String>,
}

/// Eligibility comes from each relation's committed hour, never a namespace watermark.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StatisticsDueRead {
    pub session_id: Uuid,
    pub generation: i64,
    pub location: WarehouseStateLocation,
    pub after: Option<Uuid>,
    pub limit: usize,
}

/// One bounded catalog page; sampled and unsampled relations both advance its cursor.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StatisticsRead {
    pub location: WarehouseStateLocation,
    pub names: Vec<String>,
    pub next_after: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatisticsQuery {
    pub database: Option<String>,
    pub schema: String,
    pub name: String,
    pub after_observed_at: Option<DateTime<Utc>>,
    pub after_event_id: Option<Uuid>,
    pub limit: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StatisticsObservation {
    pub event_id: Uuid,
    pub record: WarehouseStatisticsRecord,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StatisticsPage {
    pub records: Vec<StatisticsObservation>,
    pub next_after: Option<WarehouseMirrorCursor>,
}

/// Installation configuration: expired samples are hidden on read before bounded pruning removes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatisticsRetention {
    days: u16,
}

impl StatisticsRetention {
    pub fn days(days: u16) -> Result<Self, ControlError> {
        if days == 0 {
            return Err(ControlError::Invalid(
                "statistics retention must keep at least one day".into(),
            ));
        }
        Ok(Self { days })
    }

    pub(crate) fn cutoff(self, now: DateTime<Utc>) -> DateTime<Utc> {
        now - Duration::days(i64::from(self.days))
    }

    pub(crate) fn kept_days(self) -> u16 {
        self.days
    }
}

impl Default for StatisticsRetention {
    fn default() -> Self {
        Self {
            days: DEFAULT_STATISTICS_RETENTION_DAYS,
        }
    }
}

/// Builds and check results the store mirrors per node or check; unset follows the store's default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StateHistoryRetention {
    versions: Option<u16>,
}

impl StateHistoryRetention {
    pub fn versions(versions: u16) -> Result<Self, ControlError> {
        if versions == 0 {
            return Err(ControlError::Invalid(
                "state history retention must keep at least one version".into(),
            ));
        }
        Ok(Self {
            versions: Some(versions),
        })
    }

    /// The configured limit, or the store's default; never zero, so a node's latest version stays.
    #[must_use]
    pub fn kept_versions(self, store: &ControlStore) -> u16 {
        self.versions.unwrap_or(match store {
            ControlStore::Sqlite(_) => DEFAULT_SQLITE_STATE_HISTORY_VERSIONS,
            ControlStore::Postgres(_) => DEFAULT_POSTGRES_STATE_HISTORY_VERSIONS,
        })
    }
}

/// A current snapshot node's declared metadata and latest build, which the node listing leaves to node-states.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogNodeRecord {
    pub node_key: String,
    /// The snapshot node kind, such as `model`, `seed`, `source` or `audit`.
    pub kind: String,
    pub name: String,
    pub path: Option<String>,
    pub materialization: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    /// Keys of the nodes this node reads.
    pub dependencies: Vec<String>,
    /// The warehouse relation the node builds or reads.
    pub relation: Option<CatalogRelation>,
    pub column_count: Option<usize>,
    /// The newest fingerprint recorded for the node at its current relation, from any build.
    pub last_build: Option<CatalogNodeBuild>,
    /// The newest decisive build attempt in the target's newest scheduler runs and newest failed runs, or a newer build outside them.
    pub last_outcome: Option<CatalogNodeOutcome>,
    /// The current definition differs from the one `last_build` recorded; false when either is unknown.
    pub definition_changed: bool,
    /// The checks on the node by their newest result.
    pub checks: CatalogNodeChecks,
    pub snapshot_id: Uuid,
    /// An audit's node and column, which its key joins with `:` though a column may contain one; none for a singular or cross-model audit.
    pub target: Option<CatalogAuditTarget>,
}

/// The node an audit is attached to, and its column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogAuditTarget {
    /// The node's kind: `model`, `seed` or `source`.
    pub kind: String,
    pub name: String,
    pub column: Option<String>,
}

/// Checks without a result yet are not known to the server, so they are not counted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogNodeChecks {
    pub total: usize,
    pub passing: usize,
    pub warning: usize,
    /// Failed or errored.
    pub failing: usize,
}

/// `success`, `warn` or `failed`; `run_id` is the scheduler run, null for a newer build outside the scheduler.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogNodeOutcome {
    pub status: String,
    pub at: DateTime<Utc>,
    pub run_id: Option<Uuid>,
    /// The job the scheduler run ran; null for a run of no job and a build outside the scheduler.
    #[serde(default)]
    pub job_key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogRelation {
    pub database: Option<String>,
    pub schema: String,
    pub name: String,
}

/// A fingerprint row's build identity; the `sqb` run that wrote it, not a scheduler run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogNodeBuild {
    pub observed_at: DateTime<Utc>,
    pub run_id: String,
    pub version_hash: String,
}

/// A node's columns as its compiled definition infers them; `data_type` is absent when inference could not tell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LineageNodeColumns {
    pub node_key: String,
    pub kind: String,
    pub columns: Vec<LineageColumn>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LineageColumn {
    pub name: String,
    pub data_type: Option<String>,
}

/// One published column lineage edge; `transform` is the compiler's transform kind, such as `direct` or `cast`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ColumnLineageEdge {
    pub source_key: String,
    pub source_column: String,
    pub target_key: String,
    pub target_column: String,
    pub transform: String,
}

/// The column lineage reaching or leaving one node, from the current snapshot; empty before one publishes lineage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ColumnLineageRead {
    pub snapshot_id: Option<Uuid>,
    pub nodes: Vec<LineageNodeColumns>,
    pub edges: Vec<ColumnLineageEdge>,
}
