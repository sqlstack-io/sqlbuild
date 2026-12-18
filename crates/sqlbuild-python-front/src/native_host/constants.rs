//! Public constants of native host.

/// Rows per `INSERT`; SQL Server accepts at most 1,000 rows in one `VALUES` list.
pub const ROWS_PER_STATEMENT: usize = 500;

/// The module holding `StatementRecorder`, which an adapter's `ensure_schema` writes to.
pub const STATEMENT_RECORDER_MODULE: &str = "sqlbuild.adapter.contract.classes.statement_recorder";
