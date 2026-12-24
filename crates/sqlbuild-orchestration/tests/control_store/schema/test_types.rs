//! Expected control-store schema outcomes for both supported databases.

use std::collections::BTreeSet;

use crate::control_store::tests::store_test_types::Backend;
use dagnet_store::migrations::models::{MigrationPlan, StorePlan};

#[derive(Debug)]
pub(crate) struct SourceAccessTestCase {
    pub(crate) description: &'static str,
    pub(crate) setup: &'static str,
    pub(crate) expected_command: Option<&'static str>,
}

pub(crate) struct CrashRecoveryTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_acknowledged: usize,
}

pub(crate) struct WalCheckpointTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_acknowledged: usize,
    pub(crate) expected_wal_bytes: u64,
}

pub(crate) struct FirstOpenTestCase {
    pub(crate) description: &'static str,
    /// Connections opening the same new store file at once.
    pub(crate) openers: usize,
    /// New store files, each opened by every opener.
    pub(crate) rounds: usize,
    pub(crate) expected_failures: Vec<String>,
}

pub(crate) struct WalGrowthTestCase {
    pub(crate) description: &'static str,
    pub(crate) commits: usize,
    pub(crate) row_bytes: usize,
    pub(crate) expected_max_wal_bytes: u64,
}

pub(crate) struct ForeignKeyIndexTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_uncovered: Vec<(String, BTreeSet<String>)>,
}

pub(crate) struct StoreUpgradeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) list_indexes: &'static str,
    pub(crate) expected_indexes: Vec<&'static str>,
}

/// What the migration contracts need to know about one store type.
pub(crate) struct StoreDialect {
    pub(crate) backend: Backend,
    pub(crate) baseline_schema: &'static str,
    pub(crate) baseline_checksum: &'static str,
    pub(crate) time_type: &'static str,
    pub(crate) shape_sql: &'static str,
    pub(crate) recreate_command: &'static str,
}

pub(crate) struct BaselineUpgradeTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    /// The checksum a release before versioning recorded for the baseline schema.
    pub(crate) recorded_checksum: &'static str,
    pub(crate) expected_version: i64,
}

pub(crate) struct LiveWorkUpgradeTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    /// Rows naming each broken foreign key reference; SQLite checks them only on request.
    pub(crate) foreign_key_check: &'static str,
    pub(crate) expected_version: i64,
}

pub(crate) struct RewriteHistoryUpgradeTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    pub(crate) expected_request: serde_json::Value,
}

pub(crate) struct TableRebuildTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    pub(crate) expected_runs: usize,
    pub(crate) expected_version: i64,
}

pub(crate) struct MigrationRefusalTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    pub(crate) tamper: &'static str,
    pub(crate) expected_fragments: Vec<&'static str>,
}

pub(crate) struct StoreMigrationPlanTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    pub(crate) expected_plans: (StorePlan, StorePlan, Option<i64>),
    pub(crate) expected_after: (StorePlan, MigrationPlan),
}

pub(crate) struct PinnedChecksumTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    /// The line endings Git checked the SQL files out with.
    pub(crate) line_ending: &'static str,
    /// One `(component, version, checksum)` per component version: append one with each migration and never edit one.
    pub(crate) expected_checksums: &'static [(&'static str, i64, &'static str)],
}

pub(crate) struct BrokenMigrationTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    pub(crate) expected_fragment: &'static str,
    pub(crate) expected_version: Option<i64>,
}

/// A store from before the service accounts migration, built from the frozen baseline by the real migrations.
pub(crate) struct ServiceAccountUpgradeTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    /// How many versions older than the one just before service accounts the store is.
    pub(crate) versions_behind: usize,
    /// Schema objects naming service accounts in the older store.
    pub(crate) expected_objects_before: usize,
    pub(crate) expected_version: i64,
}

pub(crate) struct MigrationFilesTestCase {
    pub(crate) description: &'static str,
    /// SQL files to write to an empty directory, by file name.
    pub(crate) files: &'static [&'static str],
    /// How many of the shipped migrations the directory is compared with.
    pub(crate) migrations: usize,
    /// Each number whose files don't name exactly the migration at that version.
    pub(crate) expected_mismatches: &'static [&'static str],
}

pub(crate) struct ShippedMigrationFilesTestCase {
    pub(crate) description: &'static str,
    /// The directory of shipped migration files, under the crate.
    pub(crate) directory: &'static str,
    /// Each number whose files don't name exactly the migration at that version.
    pub(crate) expected_mismatches: &'static [&'static str],
}

pub(crate) struct SchemaComponentsTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    pub(crate) expected_components: [&'static str; 2],
    /// How many versions past the history each component ends at, in `expected_components` order.
    pub(crate) expected_versions_past_history: [i64; 2],
}

pub(crate) struct ComponentMigrationTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static StoreDialect,
    /// How many versions past the history each component ends at: core, then sqlbuild.
    pub(crate) expected_versions_past_history: [i64; 2],
}

pub(crate) struct DeliveredDecisionsIndexTestCase {
    pub(crate) description: &'static str,
    pub(crate) sql: &'static str,
    pub(crate) expected_matches_listing: bool,
}
