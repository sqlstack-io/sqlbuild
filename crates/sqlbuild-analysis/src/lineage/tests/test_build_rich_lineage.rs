use crate::lineage::tests::helpers::rich_outcome;
use crate::lineage::tests::test_types::RichLineageTestCase;

/// Each output column's transform, confidence, nullability and sorted upstream columns, read by the dialect's native analysis.
#[test]
fn given_models_when_building_rich_lineage_then_each_column_reads_its_native_lineage() {
    let test_cases = [
        RichLineageTestCase {
            description: "joins, aggregation, cast, constant and expression columns",
            dialect: "duckdb",
            sql: "SELECT o.order_id, c.name AS customer_name, SUM(o.amount) AS total, \
                  CAST(o.amount AS BIGINT) AS amount_big, 1 AS one, o.amount + c.customer_id AS mix \
                  FROM __ref(\"orders\") o JOIN __ref(\"customers\") c ON o.customer_id = c.customer_id \
                  GROUP BY 1, 2",
            expected_status: "built",
            expected_lines: &[
                "order_id direct high unknown [model:orders.order_id]",
                "customer_name direct high unknown [model:customers.name]",
                "total aggregation high unknown [model:orders.amount]",
                "amount_big cast high unknown [model:orders.amount]",
                "one constant high non_null []",
                "mix expression high unknown [model:customers.customer_id model:orders.amount]",
            ],
            expected_has_star: false,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "a root star expands the typed columns after explicit outputs",
            dialect: "duckdb",
            sql: "SELECT *, amount AS amt FROM __ref(\"orders\")",
            expected_status: "built",
            expected_lines: &[
                "amt direct high unknown [model:orders.amount]",
                "order_id star medium unknown [model:orders.order_id]",
                "customer_id star medium unknown [model:orders.customer_id]",
                "amount star medium unknown [model:orders.amount]",
            ],
            expected_has_star: true,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "a qualified star replaces an explicit output of the same name, and a product is no star",
            dialect: "duckdb",
            sql: "SELECT o.amount*2 AS gross, o.*, 0 AS amount FROM __ref(\"orders\") o",
            expected_status: "built",
            expected_lines: &[
                "gross expression high unknown [model:orders.amount]",
                "order_id star medium unknown [model:orders.order_id]",
                "customer_id star medium unknown [model:orders.customer_id]",
                "amount star medium unknown [model:orders.amount]",
            ],
            expected_has_star: true,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "a star qualified by a reference call, and a decimal before a product, which is no star",
            dialect: "duckdb",
            sql: "SELECT 100.*__ref(\"orders\").amount AS pct, __ref(\"orders\").* FROM __ref(\"orders\")",
            expected_status: "built",
            expected_lines: &[
                "pct expression high unknown [model:orders.amount]",
                "order_id star medium unknown [model:orders.order_id]",
                "customer_id star medium unknown [model:orders.customer_id]",
                "amount star medium unknown [model:orders.amount]",
            ],
            expected_has_star: true,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "stars under a set operation still mark the model as projecting a star",
            dialect: "duckdb",
            sql: "SELECT * FROM __ref(\"customers\") UNION ALL SELECT * FROM __ref(\"customers\")",
            expected_status: "built",
            expected_lines: &[
                "customer_id direct high unknown [model:customers.customer_id]",
                "name direct high unknown [model:customers.name]",
            ],
            expected_has_star: true,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "a CTE star over a join with a seed",
            dialect: "duckdb",
            sql: "WITH t AS (SELECT o.*, r.label FROM __ref(\"orders\") o \
                  LEFT JOIN __seed(\"regions\") r ON o.customer_id = r.region_id) \
                  SELECT order_id, COALESCE(label, 'none') AS label, amount FROM t",
            expected_status: "built",
            expected_lines: &[
                "order_id direct high unknown [model:orders.order_id]",
                "label expression high non_null [seed:regions.label]",
                "amount direct high unknown [model:orders.amount]",
            ],
            expected_has_star: false,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "set operation branches merge sorted upstreams",
            dialect: "duckdb",
            sql: "SELECT customer_id, amount FROM __ref(\"orders\") UNION ALL \
                  SELECT customer_id, 0 FROM __ref(\"customers\")",
            expected_status: "built",
            expected_lines: &[
                "customer_id direct high unknown \
                 [model:customers.customer_id model:orders.customer_id]",
                "amount direct high unknown [model:orders.amount]",
            ],
            expected_has_star: false,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "an unknown qualifier, and a column only one joined resource has",
            dialect: "duckdb",
            sql: "SELECT missing.thing, order_id FROM __ref(\"orders\") o \
                  JOIN __ref(\"customers\") c ON TRUE",
            expected_status: "built",
            expected_lines: &[
                "thing constant medium unknown []",
                "order_id direct high unknown [model:orders.order_id]",
            ],
            expected_has_star: false,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "a resource without known columns",
            dialect: "duckdb",
            sql: "SELECT x FROM __source(\"unknown_feed\")",
            expected_status: "built",
            expected_lines: &["x direct high unknown [source:unknown_feed.x]"],
            expected_has_star: false,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "PostgreSQL reads a null test as never null",
            dialect: "postgresql",
            sql: "SELECT order_id, amount IS NULL AS no_amount FROM __ref(\"orders\")",
            expected_status: "built",
            expected_lines: &[
                "order_id direct high unknown [model:orders.order_id]",
                "no_amount expression high non_null [model:orders.amount]",
            ],
            expected_has_star: false,
            expected_detail: None,
        },
        RichLineageTestCase {
            description: "SQL the native parser cannot read skips the model with its reason",
            dialect: "duckdb",
            sql: "SELECT FROM WHERE",
            expected_status: "skipped",
            expected_lines: &[],
            expected_has_star: false,
            expected_detail: Some(
                "the duckdb parser cannot read Syntax error at or near 'WHERE' at line 1, column 13",
            ),
        },
        RichLineageTestCase {
            description: "a dialect no native parser reads skips the model, as compile's P026 says",
            dialect: "mysql",
            sql: "SELECT order_id FROM __ref(\"orders\")",
            expected_status: "skipped",
            expected_lines: &[],
            expected_has_star: false,
            expected_detail: Some("no native parser reads the mysql dialect"),
        },
    ];
    for test_case in test_cases {
        let (status, lines, has_star, detail) = rich_outcome(test_case.dialect, test_case.sql);
        assert_eq!(
            status, test_case.expected_status,
            "{}",
            test_case.description
        );
        assert_eq!(lines, test_case.expected_lines, "{}", test_case.description);
        assert_eq!(
            has_star, test_case.expected_has_star,
            "{}",
            test_case.description
        );
        assert_eq!(
            detail.as_deref(),
            test_case.expected_detail,
            "{}",
            test_case.description
        );
    }
}
