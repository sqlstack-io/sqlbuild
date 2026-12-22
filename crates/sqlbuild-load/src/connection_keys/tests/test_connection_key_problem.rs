use crate::connection_keys::main::connection_key_problem::connection_key_problem;
use crate::connection_keys::tests::test_types::ConnectionKeyProblemTestCase;

#[test]
fn given_a_target_connection_when_checking_its_keys_then_only_keys_no_client_takes_or_only_sqlload_uses_are_refused()
 {
    let test_cases = [
        ConnectionKeyProblemTestCase {
            description: "a key only SQLLoad can't use yet still loads, since loads write through SQLBuild's session",
            kind: "postgres",
            keys: &["kind", "host", "dbname", "krbsrvname"],
            expected_problem: None,
        },
        ConnectionKeyProblemTestCase {
            description: "a key only SQLBuild reads is fine on a target",
            kind: "snowflake",
            keys: &["account", "user", "secondary_roles"],
            expected_problem: None,
        },
        ConnectionKeyProblemTestCase {
            description: "a misspelt key is refused by name",
            kind: "postgres",
            keys: &["host", "dbnmae"],
            expected_problem: Some(
                "dbnmae isn't a postgres connection key; check its spelling against the postgres adapter's connection settings",
            ),
        },
        ConnectionKeyProblemTestCase {
            description: "a key only SQLLoad's own projects use is refused on a target",
            kind: "postgres",
            keys: &["host", "ssh"],
            expected_problem: Some(
                "ssh is a postgres connection key only SQLLoad's own projects can use yet, not SQLBuild's targets",
            ),
        },
        ConnectionKeyProblemTestCase {
            description: "a Snowflake key on a DuckDB connection is refused with how to switch the adapter",
            kind: "duckdb",
            keys: &["database", "warehouse"],
            expected_problem: Some(
                "warehouse isn't a duckdb connection key but a Snowflake one; if this is a Snowflake local config, add `adapter = \"snowflake\"` at the top of sqlbuild_local.toml, before any section",
            ),
        },
        ConnectionKeyProblemTestCase {
            description: "a DuckDB connection's other unknown key is refused as misspelt",
            kind: "duckdb",
            keys: &["database", "storage_compatibility_version"],
            expected_problem: Some(
                "storage_compatibility_version isn't a duckdb connection key; check its spelling against the duckdb adapter's connection settings",
            ),
        },
        ConnectionKeyProblemTestCase {
            description: "a warehouse SQLLoad doesn't share keeps its own checks",
            kind: "sqlserver",
            keys: &["server", "anything"],
            expected_problem: None,
        },
        ConnectionKeyProblemTestCase {
            description: "a DuckDB connection read from a project profile keeps SQLBuild's routing keys",
            kind: "duckdb",
            keys: &["source", "profile", "target", "project_dir", "profiles_dir"],
            expected_problem: None,
        },
        ConnectionKeyProblemTestCase {
            description: "a MotherDuck connection may set read_only, which SQLBuild refuses only when true",
            kind: "motherduck",
            keys: &["database", "read_only"],
            expected_problem: None,
        },
        ConnectionKeyProblemTestCase {
            description: "BigQuery sign-in keys SQLBuild reads are fine on a target",
            kind: "bigquery",
            keys: &[
                "project",
                "service_account_key",
                "impersonate_service_account",
            ],
            expected_problem: None,
        },
        ConnectionKeyProblemTestCase {
            description: "Databricks sign-in keys SQLBuild reads are fine on a target",
            kind: "databricks",
            keys: &["server_hostname", "http_path", "client_id", "client_secret"],
            expected_problem: None,
        },
        ConnectionKeyProblemTestCase {
            description: "a retired key is unknown, and the first bad key is the one reported",
            kind: "databricks",
            keys: &["server_hostname", "host", "warehouse_id"],
            expected_problem: Some(
                "host isn't a databricks connection key; check its spelling against the databricks adapter's connection settings",
            ),
        },
        ConnectionKeyProblemTestCase {
            description: "a DuckDB leftover path, which DuckDB never read (its file is database), is refused",
            kind: "duckdb",
            keys: &["database", "path"],
            expected_problem: Some(
                "path isn't a duckdb connection key; check its spelling against the duckdb adapter's connection settings",
            ),
        },
        ConnectionKeyProblemTestCase {
            description: "a DuckDB connection's schema is refused with the fix: set it on the target",
            kind: "duckdb",
            keys: &["database", "schema"],
            expected_problem: Some(
                "schema isn't a duckdb connection key; set schema on the target",
            ),
        },
        ConnectionKeyProblemTestCase {
            description: "a Postgres database, which psycopg never accepted (dbname names it), is refused",
            kind: "postgres",
            keys: &["host", "database"],
            expected_problem: Some(
                "database isn't a postgres connection key; check its spelling against the postgres adapter's connection settings",
            ),
        },
        ConnectionKeyProblemTestCase {
            description: "a Postgres connection's schema is refused with the fix: set it on the target",
            kind: "postgres",
            keys: &["host", "dbname", "schema"],
            expected_problem: Some(
                "schema isn't a postgres connection key; set schema on the target",
            ),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            connection_key_problem(test_case.kind, test_case.keys).as_deref(),
            test_case.expected_problem,
            "{}",
            test_case.description
        );
    }
}
