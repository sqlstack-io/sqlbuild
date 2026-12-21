use serde_json::{Value, json};

use crate::compiler::tests::helpers::{generic_lexical_syntax, plan_json};

/// The rendered SQL of a model test whose real model calls a UDF in its projection.
pub(crate) fn projected_udf_call_sql(dialect: &str) -> String {
    let request = json!({
        "lexicalSyntax": generic_lexical_syntax(),
        "models": [
            {"name": "orders", "querySql": "SELECT o.order_id, __udf(\"is_open\")(o.status) AS is_open FROM __source(\"raw_orders\") AS o"}
        ],
        "functions": [{"name": "is_open", "udfPrefix": "analytics__is_open", "udfSuffix": ""}],
        "tests": [{
            "name": "orders_case", "fileLabel": "tests/orders.sql",
            "payload": {
                "kind": "model",
                "authoredCtes": [{"name": "__source__raw_orders", "sqlBody": "SELECT 1 AS order_id, 'open' AS status"}],
                "expectedCtes": [{"name": "__expected__orders", "sqlBody": "SELECT 1 AS order_id, TRUE AS is_open"}],
                "expectedModelNames": ["orders"]
            }
        }],
        "sqlAnalysisEnabled": true, "sqlAnalysisDialect": dialect
    });
    let response: Value =
        serde_json::from_str(&plan_json(&request.to_string()).expect("planning succeeds"))
            .expect("valid JSON");
    response["artifacts"][0]["sql"]
        .as_str()
        .expect("rendered SQL")
        .to_owned()
}

/// A direct test's unreadable expected columns are a plan error; named ones count rows by position.
pub(crate) fn unreadable_direct_test_expected_columns_are_a_plan_error() -> bool {
    let plan = |expected: &str| {
        plan_json(
            &json!({
                "lexicalSyntax": generic_lexical_syntax(),
                "models": [],
                "functions": [{
                    "name": "family", "udfPrefix": "main.family(", "udfSuffix": ")",
                    "tableFunctionPrefix": "main.family(", "tableFunctionSuffix": ")"
                }],
                "tests": [{
                    "name": "family_case",
                    "fileLabel": "tests/family.sql",
                    "payload": {
                        "kind": "direct",
                        "mode": "udf",
                        "actualCte": {"name": "__udf_actual__", "sqlBody": "SELECT __udf(\"family\")('a')"},
                        "expectedCte": {"name": "__udf_expected__", "sqlBody": expected}
                    }
                }],
                "sqlAnalysisEnabled": false,
                "sqlAnalysisDialect": "duckdb",
                "setDifferenceOperator": "EXCEPT"
            })
            .to_string(),
        )
    };
    let cast = plan("SELECT v.x::VARCHAR FROM (VALUES ('a'), ('a')) AS v(x)")
        .expect_err("a cast without an alias can't be read");
    assert!(
        cast.starts_with("sql_test_expected_columns:")
            && cast.contains(
                "SQL test 'family_case' in 'tests/family.sql': the columns of __udf_expected__ can't be read"
            )
            && cast.contains("compared with __udf_actual__ by position"),
        "{cast}"
    );
    let aliased = plan("SELECT v.x::VARCHAR AS x FROM (VALUES ('a'), ('a')) AS v(x)")
        .expect("an aliased cast plans");
    assert!(
        aliased.contains("SELECT x, -1 AS __sqlbuild_side FROM __expected")
            && aliased.contains("GROUP BY x")
            && !aliased.contains(" EXCEPT "),
        "{aliased}"
    );
    let empty =
        plan("SELECT * FROM __EMPTY_FIXTURE()").expect("an empty-fixture direct test plans");
    assert!(empty.contains(" EXCEPT "), "{empty}");
    true
}
