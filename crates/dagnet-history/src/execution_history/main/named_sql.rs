//! `named_sql`: a PostgreSQL statement with the host's table prefix in place.

use crate::execution_history::constants::TABLE_PREFIX_PLACEHOLDER;
use crate::execution_history::models::HistoryNames;

/// `sql` with every `{prefix}` replaced by the host's PostgreSQL table prefix.
pub fn named_sql(sql: &str, names: &HistoryNames) -> String {
    sql.replace(TABLE_PREFIX_PLACEHOLDER, names.table_prefix)
}
