//! What an aged store holds and what a background statement costs on it.

use crate::control_store::tests::store_test_types::{Backend, TestStore};

/// How a backend numbers seeded rows and shows a statement's plan and work.
pub(crate) struct AgedStoreDialect {
    /// A `FROM` clause numbering rows `$3` to `$4` as `i`.
    pub(crate) series: &'static str,
    /// What goes before a statement to read its plan.
    pub(crate) explain: &'static str,
    /// The column holding each line of the plan.
    pub(crate) plan_column: &'static str,
    /// What joins the plan's lines so each node starts with `->`: SQLite gives one node per line, and PostgreSQL marks each node after the first.
    pub(crate) node_separator: &'static str,
}

/// A migrated store and its backend's dialect.
pub(crate) struct AgedStore {
    pub(crate) fixture: TestStore,
    pub(crate) dialect: &'static AgedStoreDialect,
}

/// One background statement's measured work and the scans its plan makes that read a table whole.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StatementCost {
    pub(crate) name: &'static str,
    /// Buffers touched on PostgreSQL and VM steps on SQLite.
    pub(crate) work: u64,
    pub(crate) full_scans: Vec<String>,
}

pub(crate) struct PlatformRetentionCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) dialect: &'static AgedStoreDialect,
    /// History events in the smaller and the larger store.
    pub(crate) history: (i64, i64),
    /// Expired heartbeats and alerts in each store.
    pub(crate) expired: (i64, i64),
    /// How much more work, in percent of the smaller store's, any statement or writer turn may do on the larger.
    pub(crate) expected_most_growth_percent: u64,
    pub(crate) expected_expired_left: i64,
}
