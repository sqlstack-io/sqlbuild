//! Fixed names and tables of native compiler checks.

use polyglot_sql::DialectType;

/// The adapters whose function types are checked, with the dialect name and parser of each.
pub(crate) const FUNCTION_TYPE_DIALECTS: [(&str, &str, DialectType); 4] = [
    ("duckdb", "duckdb", DialectType::DuckDB),
    ("bigquery", "bigquery", DialectType::BigQuery),
    ("snowflake", "snowflake", DialectType::Snowflake),
    ("databricks", "databricks", DialectType::Databricks),
];
/// `to_dict()` fields the CTE alias walk reads.
pub(crate) const CTES_FIELD: &str = "ctes";
pub(crate) const ALIAS_FIELD: &str = "alias";
pub(crate) const NAME_FIELD: &str = "name";

/// Opening and closing quotes of identifiers SQL tests list as expected columns.
pub(crate) const SQL_TEST_IDENTIFIER_QUOTES: [(char, char); 3] =
    [('"', '"'), ('`', '`'), ('[', ']')];

/// The SQL-analysis dialect whose VARIANT, OBJECT and ARRAY test columns compare by `TO_JSON`.
pub(crate) const JSON_COMPARED_DIALECT: &str = "snowflake";

pub(crate) const REF_PREFIX: &str = "__ref__";
pub(crate) const SOURCE_PREFIX: &str = "__source__";
pub(crate) const SEED_PREFIX: &str = "__seed__";
pub(crate) const DBT_REF_PREFIX: &str = "__dbt_ref__";
pub(crate) const TABLE_FUNCTION_PREFIX: &str = "__table_fn__";
pub(crate) const MOCK_CTE_PREFIXES: [&str; 5] = [
    REF_PREFIX,
    SOURCE_PREFIX,
    SEED_PREFIX,
    DBT_REF_PREFIX,
    TABLE_FUNCTION_PREFIX,
];
pub(crate) const EXPECTED_PREFIX: &str = "__expected__";
pub(crate) const ASSERT_PREFIX: &str = "__assert__";
pub(crate) const REF_FUNCTION: &str = "__ref";
pub(crate) const SOURCE_FUNCTION: &str = "__source";
pub(crate) const SEED_FUNCTION: &str = "__seed";
pub(crate) const DBT_REF_FUNCTION: &str = "__dbt_ref";
