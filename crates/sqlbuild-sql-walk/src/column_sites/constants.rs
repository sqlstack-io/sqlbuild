//! Scope roles and names the column-site walk reports and reads.

use sqlbabel_syntax::Dialect;

pub(crate) const ROOT_SCOPE: &str = "root";
pub(crate) const DERIVED_SCOPE: &str = "derived";
pub(crate) const SUBQUERY_SCOPE: &str = "subquery";
pub(crate) const CTE_SCOPE_PREFIX: &str = "cte:";
pub(crate) const STAR: &str = "*";

/// Dialects that name a table function's one value column after the function's alias, as in `UNNEST(x) AS amount`.
pub(crate) const FUNCTION_ALIAS_COLUMN_DIALECTS: [Dialect; 3] =
    [Dialect::DuckDB, Dialect::PostgreSQL, Dialect::BigQuery];
