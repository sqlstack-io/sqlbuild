//! What an aged store holds and what a background statement costs on it.

use chrono::{DateTime, Utc};
use dagnet_store::store::models::Parameter;

use crate::control_store::tests::store_test_types::{Backend, TestStore};

/// How a backend numbers seeded rows and shows a statement's plan and work.
pub(crate) struct AgedStoreDialect {
    /// A `FROM` clause numbering rows `$3` to `$4` as `i`.
    pub(crate) series: &'static str,
    /// An expression giving row `i` a UUID of its own.
    pub(crate) uuid: &'static str,
    /// What goes before a statement to read its plan.
    pub(crate) explain: &'static str,
    /// The column holding each line of the plan.
    pub(crate) plan_column: &'static str,
    /// What joins the plan's lines so each node starts with `->`: SQLite gives one node per line, and PostgreSQL marks each node after the first.
    pub(crate) node_separator: &'static str,
    /// The time `$1` less `i` seconds, stored as the backend stores a time, so seeded rows each have a time of their own.
    pub(crate) seconds_before: &'static str,
    /// Each index with its table and leading column, as `index_name`, `table_name` and `leading_column`, where a plan's index condition may leave that column out and walk the whole index; no rows for SQLite, whose `SEARCH` always uses the leading column and whose whole-index walk is a `SCAN`.
    pub(crate) leading_columns: &'static str,
}

/// How much of a target's history an aged store holds: runs of the target's jobs, each with its job's nodes, and check results, table statistics and fingerprints spread over the models.
pub(crate) struct AgedTargetHistory {
    pub(crate) runs: i64,
    pub(crate) audit_results: i64,
    pub(crate) statistics: i64,
    pub(crate) fingerprints: i64,
    /// Checks the results belong to, and models the statistics and fingerprints describe.
    pub(crate) checks: i64,
    pub(crate) models: i64,
}

/// A migrated store and its backend's dialect.
pub(crate) struct AgedStore {
    pub(crate) fixture: TestStore,
    pub(crate) dialect: &'static AgedStoreDialect,
    /// The numbers of the first history plan, the last history plan and the expired plans, whose diffs a pass must keep, keep and delete.
    pub(crate) sampled_plans: [(i64, i64); 3],
}

/// A count of rows left after a pass, with the parameter it takes at the store's clock.
pub(crate) type RowsLeftCount = (&'static str, fn(DateTime<Utc>) -> Parameter);

/// A read as the aged-store test measures it: the name it reports, its statement and its parameters at the store's clock.
pub(crate) type MeasuredRead<'a> = (
    &'static str,
    &'static str,
    &'a dyn Fn(DateTime<Utc>) -> Vec<Parameter>,
);

/// A paged retention deletion as the aged-store test runs it: the name its step carries, its statement, the page it deletes and its horizon at the store's clock.
pub(crate) struct PagedDeletion {
    pub(crate) name: &'static str,
    pub(crate) sql: String,
    pub(crate) page: i64,
    pub(crate) cutoff: Box<dyn Fn(DateTime<Utc>) -> DateTime<Utc>>,
}

/// One background statement's measured work and the scans its plan makes that read a table whole.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StatementCost {
    pub(crate) name: &'static str,
    /// Buffers touched on PostgreSQL and VM steps on SQLite.
    pub(crate) work: u64,
    pub(crate) full_scans: Vec<String>,
}

pub(crate) struct RetentionCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) dialect: &'static AgedStoreDialect,
    /// History events in the smaller and the larger store.
    pub(crate) history: (i64, i64),
    /// Rows of each kind past its horizon in each store.
    pub(crate) expired: i64,
    /// How much more work, in percent of the smaller store's, any statement or writer turn may do on the larger.
    pub(crate) expected_most_growth_percent: u64,
    pub(crate) expected_expired_left: [i64; 6],
    /// History events, server requests, plans, plan diffs, location instances and sensor evaluations left in the smaller and the larger store.
    pub(crate) expected_history_left: ([i64; 6], [i64; 6]),
    /// Diffs left of the first history plan, the last history plan and the expired plans.
    pub(crate) expected_sampled_diffs: [i64; 3],
}

/// What retention costs on an aged store and what a pass leaves.
pub(crate) struct RetentionCost {
    pub(crate) statements: Vec<StatementCost>,
    /// The most SQLite VM steps one retention writer turn took.
    pub(crate) costliest_turn: u64,
    /// Rows past their horizon left after the pass: events, server requests, plans, plan diffs, location instances and sensor evaluations.
    pub(crate) expired_left: [i64; 6],
    /// History rows left after the pass, in the same order.
    pub(crate) history_left: [i64; 6],
    /// Diffs left of the plans `AgedStore::sampled_plans` names, found by request id.
    pub(crate) sampled_diffs: [i64; 3],
}

pub(crate) struct SinkReportCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) dialect: &'static AgedStoreDialect,
    /// Sink delivery reports inside the read's week, the same in both stores.
    pub(crate) recent: i64,
    /// Sink delivery reports from before the week, and other location health reports, in the smaller and the larger store.
    pub(crate) history: ((i64, i64), (i64, i64)),
    /// How much more work, in percent of the smaller store's, the read may do on the larger.
    pub(crate) expected_most_growth_percent: u64,
    pub(crate) expected_location_reports: usize,
}

pub(crate) struct CheckReadCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) dialect: &'static AgedStoreDialect,
    /// Checks the results are spread over, the same in both stores.
    pub(crate) checks: i64,
    /// Check results in the smaller and the larger store.
    pub(crate) results: (i64, i64),
    /// How much more work, in percent of the smaller store's, either read may do on the larger.
    pub(crate) expected_most_growth_percent: u64,
    /// Newest results, one per check, and recent outcomes across every check.
    pub(crate) expected_rows: (usize, usize),
}
