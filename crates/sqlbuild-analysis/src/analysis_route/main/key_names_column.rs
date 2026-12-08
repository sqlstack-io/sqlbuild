//! Whether a model key, such as a `unique_key` entry, names a contract column the way the warehouse will read it.

use crate::analysis_route::_helpers::dialects::resolved_names::same_resolved_name;
use crate::analysis_route::constants::SNOWFLAKE_DIALECT;

/// Whether `key` names the contract column written `column` in `dialect`: the column resolves as written unquoted, and the key as the executor renders it, quoted except on Snowflake, which upper-cases keys. Exact without the dialect's native module.
#[must_use]
pub fn key_names_column(dialect: Option<&str>, column: &str, key: &str) -> bool {
    same_resolved_name(
        dialect,
        (column, false),
        (key, dialect != Some(SNOWFLAKE_DIALECT)),
    )
}
