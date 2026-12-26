//! Whether a dialect refuses a word as a bare relation name, so the name needs quotes.

use sqlbabel_syntax::Dialect;

/// Whether `dialect_name` refuses `word`, in any case, as a bare relation name; a dialect SQLBabel does not parse quotes nothing.
#[must_use]
pub fn reserves_relation_name(dialect_name: &str, word: &str) -> bool {
    let dialect = match dialect_name {
        "duckdb" | "motherduck" => Dialect::DuckDB,
        "postgres" | "postgresql" => Dialect::PostgreSQL,
        "snowflake" => Dialect::Snowflake,
        "sqlite" => Dialect::SQLite,
        "bigquery" => Dialect::BigQuery,
        "clickhouse" => Dialect::ClickHouse,
        "databricks" => Dialect::Databricks,
        "tsql" => Dialect::SqlServer,
        _ => return false,
    };
    sqlbabel_parse::reserves_name(word, dialect) == Some(true)
}
