//! SQLBuild's diagnostic logger names and record fields for DagNet's routing, and `--debug` line widths.

/// The root SQLBuild logger name.
pub const LOGGER_ROOT_NAME: &str = "sqlbuild";
/// The prefix of every SQLBuild child logger name.
pub const LOGGER_PREFIX: &str = "sqlbuild.";
/// Dagnet logs recovery of SQLBuild warehouse connections under this name.
pub const RECOVERY_LOGGER: &str = "dagnet.execution";
/// The prefix of every SQLBuild structured record field.
pub const FIELD_PREFIX: &str = "sqlbuild_";
/// The record field holding a SQL statement's digest.
pub const SQL_DIGEST_FIELD: &str = "sqlbuild_sql_digest";
/// The record field holding SQL text.
pub const SQL_TEXT_FIELD: &str = "sqlbuild_sql";
/// The record field marking a trusted private SQL record.
pub const SQL_PRIVATE_RECORD_FIELD: &str = "sqlbuild_private_sql_record";
/// The logger name of every retained SQL diagnostic.
pub const SQL_LOGGER_NAME: &str = "sqlbuild.sql";
/// The producer of retained diagnostics.
pub const DIAGNOSTIC_PRODUCER: &str = "sqlbuild";
/// The SQL action, intent and query ID record fields, in record order.
pub const SQL_ACTION_FIELD: &str = "sqlbuild_sql_action";
pub const SQL_INTENT_FIELD: &str = "sqlbuild_sql_intent";
pub const SQL_QUERY_ID_FIELD: &str = "sqlbuild_sql_query_id";

/// Statements a diagnostics console line shows inline instead of in a block.
pub(crate) const INLINE_SQL_STATEMENTS: [&str; 3] = ["BEGIN", "COMMIT", "ROLLBACK"];
/// The rule above and below a block of logged SQL.
pub(crate) const SQL_SEPARATOR_WIDTH: usize = 80;
