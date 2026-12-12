//! Limits bound each authenticated warehouse observation transaction.

use crate::warehouse_metadata::models::WarehouseHistoryKind;

/// Statistics relations sampled per page, and other bounded statistics work; each sample is a query.
pub const MAX_HISTORY_RECORDS: usize = 100;
/// Rows of one state-table or catalog page; the reply's byte budget usually ends a page first.
pub const MAX_HISTORY_PAGE_RECORDS: usize = 2000;
/// Encoded records one page carries before the reader ends it, far below the API body bound.
pub const HISTORY_PAGE_BYTES: usize = 8 * 1024 * 1024;
/// Hex characters of a record's hash: 128 bits.
pub(crate) const RECORD_HASH_CHARS: usize = 32;
/// Record hashes one read page returns: about 330 KB of hex.
pub const RECORD_HASH_PAGE: usize = 10_000;
/// Hashes one removal request names, and rows one removal transaction deletes, so writers never wait long.
pub const RECORD_REMOVAL_CHUNK: usize = 500;
pub(crate) const CATALOG_MIRROR: &str = "sqb_warehouse_catalog";
/// The table part of a catalog relation's scoped event id.
pub(crate) const CATALOG_EVENT_TABLE: &str = "catalog";
pub(crate) const DEFAULT_STATISTICS_RETENTION_DAYS: u16 = 90;
/// Builds and check results a SQLite store keeps per node or check unless configured.
pub const DEFAULT_SQLITE_STATE_HISTORY_VERSIONS: u16 = 5;
/// The PostgreSQL default matches the janitor's `direct_state_history_versions` default.
pub const DEFAULT_POSTGRES_STATE_HISTORY_VERSIONS: u16 = 20;
/// Mirrored state-history rows one pruning transaction reads, and at most deletes, so writers never wait long.
pub(crate) const STATE_HISTORY_PRUNE_BATCH: usize = 500;
/// Namespaces one probe for kept versions names, so it stays well under SQLite's compound-select and parameter limits.
pub(crate) const NAMESPACE_PROBES_PER_STATEMENT: usize = 100;
/// The text columns that, with its location, name a build's node in one state namespace.
pub(crate) const FINGERPRINT_NAMESPACE: [&str; 8] = [
    "target",
    "state_database",
    "state_schema",
    "node_type",
    "node_name",
    "target_database",
    "target_schema",
    "target_name",
];

/// The text columns that, with its location, name a check result's state namespace; its check is its binding, or its audit name when it has none.
pub(crate) const AUDIT_NAMESPACE: [&str; 3] = ["target", "state_database", "state_schema"];
/// Free pages, as a share of the SQLite file, above which pruning returns the space to the disk.
pub(crate) const SQLITE_RECLAIM_FREE_SHARE: f64 = 0.25;
/// Free pages below this are not worth reclaiming, whatever their share.
pub(crate) const SQLITE_RECLAIM_MIN_FREE_PAGES: i64 = 1024;
/// Free pages one incremental vacuum step returns to the disk.
pub(crate) const SQLITE_RECLAIM_STEP_PAGES: i64 = 4096;
/// SQLite's `auto_vacuum` value for incremental mode.
pub(crate) const SQLITE_AUTO_VACUUM_INCREMENTAL: i64 = 2;
/// Column-lineage node definitions read per query, well under every backend's bound parameter limit.
pub(crate) const LINEAGE_DEFINITION_BATCH: usize = 1000;
/// Mirrored tables a plan preview needs synced cleanly; observations only refine it into knowns.
pub(crate) const PREVIEW_REQUIRED_TABLES: [WarehouseHistoryKind; 3] = [
    WarehouseHistoryKind::Catalog,
    WarehouseHistoryKind::Fingerprints,
    WarehouseHistoryKind::Consumption,
];

/// The target's newest runs read for node outcomes, and as many newest failed or warned runs; never other targets'.
pub(crate) const OUTCOME_RECENT_RUNS: i64 = 25;
/// How far back, in runs, the newest failed or warned runs are looked for.
pub(crate) const OUTCOME_FAILURE_WINDOW: i64 = 500;
/// Records one ingestion transaction applies before committing, so a page never holds the write lock long: each record is about three statements, so a chunk holds the lock for about 150 round trips to the control database.
pub(crate) const INGESTION_CHUNK_RECORDS: usize = 50;

/// The audit result metadata field marking a failure its build let through.
pub(crate) const IGNORED_KEY: &str = "ignored";
/// The mirrored catalog of one location's target, with when each relation was observed.
pub(crate) const SYNCED_CATALOG_SQL: &str = "SELECT record_json, observed_at, scan_id, received_at FROM sqb_warehouse_catalog \
    WHERE location_id=$1 AND target=$2 ORDER BY state_database, state_schema, event_id";
/// The development locations of one target, by project path.
pub(crate) const DEVELOPMENT_LOCATIONS_SQL: &str =
    "SELECT project_path, location_id FROM sqb_development_locations WHERE target=$1";
/// The runtime request key a completed sync sends with the state locations it read and their quiet tokens: `{"dynamic_resume": [...]}`.
pub const DYNAMIC_RESUME_REQUEST: &str = "dynamic_resume";
/// Prefix of the `recorded_by` a location sync writes on the holds it resumes, before the location ID.
pub const DYNAMIC_RESUME_RECORDER: &str = "location-sync:";
