use crate::sql_tokens::main::query_fingerprint::query_fingerprint;

/// The dialects SQLBabel tokenizes for the warehouses SQLBuild builds on.
const WAREHOUSE_DIALECTS: [&str; 8] = [
    "bigquery",
    "clickhouse",
    "databricks",
    "duckdb",
    "postgres",
    "snowflake",
    "sqlite",
    "tsql",
];

#[test]
fn given_each_warehouse_dialect_when_fingerprinting_then_its_tokens_are_built_in() {
    for dialect in WAREHOUSE_DIALECTS {
        let fingerprint: Result<String, String> =
            query_fingerprint("select id, amount from orders", dialect);
        assert!(fingerprint.is_ok(), "{dialect}: {fingerprint:?}");
    }
}
