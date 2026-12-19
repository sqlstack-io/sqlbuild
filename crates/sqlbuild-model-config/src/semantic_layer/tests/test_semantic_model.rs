use crate::semantic_layer::tests::helpers::{keys, map, names, no_snapshot, semantic_summary};
use crate::semantic_layer::tests::test_types::SemanticModelTestCase;
use crate::tests::test_types::Value;

#[test]
fn given_semantic_blocks_when_reading_them_then_metrics_dimensions_and_time_dimension_are_kept() {
    let test_cases = [
        SemanticModelTestCase {
            description: "a fact table with an aggregation, a ratio and a shifted metric",
            model: "marts.fct_orders",
            semantic: map(&[
                (
                    "default_time_dimension",
                    map(&[("ordered_at", map(&[("granularity", Value::Str("day"))]))]),
                ),
                ("dimensions", names(&["country", "status"])),
                (
                    "metrics",
                    map(&[
                        (
                            "total_revenue",
                            map(&[
                                ("agg", Value::Str("sum")),
                                ("expr", Value::Str("net_amount")),
                                ("filter", Value::Str("status = 'paid'")),
                            ]),
                        ),
                        (
                            "avg_order_value",
                            map(&[("expr", Value::Str("total_revenue / order_count"))]),
                        ),
                        (
                            "revenue_prior_year",
                            map(&[
                                ("metric", Value::Str("total_revenue")),
                                ("time_shift", Value::Str("-1 year")),
                            ]),
                        ),
                    ]),
                ),
            ]),
            keys: keys(
                &["order_id"],
                &[(
                    &["customer_id"],
                    "__ref(\"marts.dim_customers\")",
                    &["customer_id"],
                )],
            ),
            snapshot: no_snapshot(),
            expected_summary: "time=ordered_at/day; dims=country,status; metrics=total_revenue:Aggregation { agg: \"sum\", expr: \"net_amount\" }[status = 'paid'],avg_order_value:Derived { expr: \"total_revenue / order_count\" },revenue_prior_year:Offset { metric: \"total_revenue\", time_shift: \"-1 year\" }; entities=fct_orders:primary(order_id),dim_customers:foreign(customer_id)->__ref(\"marts.dim_customers\")(customer_id)",
        },
        SemanticModelTestCase {
            description: "a dimension defined by a SQL expression",
            model: "marts.fct_orders",
            semantic: map(&[(
                "dimensions",
                map(&[(
                    "order_month",
                    map(&[("expr", Value::Str("date_trunc('month', ordered_at)"))]),
                )]),
            )]),
            keys: keys(&[], &[]),
            snapshot: no_snapshot(),
            expected_summary: "time=; dims=order_month=date_trunc('month', ordered_at); metrics=; entities=",
        },
        SemanticModelTestCase {
            description: "a model without a semantic block",
            model: "marts.fct_orders",
            semantic: Value::Null,
            keys: keys(&["order_id"], &[]),
            snapshot: no_snapshot(),
            expected_summary: "none",
        },
        SemanticModelTestCase {
            description: "an unknown key in the block, such as a separate measures block",
            model: "marts.fct_orders",
            semantic: map(&[("measures", map(&[]))]),
            keys: keys(&[], &[]),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic block has unsupported key 'measures' | block accepts default_time_dimension, dimensions, metrics, entities",
        },
        SemanticModelTestCase {
            description: "an aggregation the block does not know",
            model: "marts.fct_orders",
            semantic: map(&[(
                "metrics",
                map(&[(
                    "m",
                    map(&[("agg", Value::Str("median")), ("expr", Value::Str("x"))]),
                )]),
            )]),
            keys: keys(&[], &[]),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic metric 'm' has agg 'median' | agg is one of sum, count, count_distinct, avg, min, max",
        },
        SemanticModelTestCase {
            description: "an aggregation without the expression it aggregates",
            model: "marts.fct_orders",
            semantic: map(&[("metrics", map(&[("m", map(&[("agg", Value::Str("sum"))]))]))]),
            keys: keys(&[], &[]),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic metric 'm' must set agg and expr, expr alone, or metric and time_shift | for example m (agg sum, expr amount), m (expr \"revenue / orders\") or m (metric revenue, time_shift \"-1 year\")",
        },
        SemanticModelTestCase {
            description: "a dimension listed twice",
            model: "marts.fct_orders",
            semantic: map(&[("dimensions", names(&["country", "country"]))]),
            keys: keys(&[], &[]),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic dimensions repeat 'country' | ",
        },
        SemanticModelTestCase {
            description: "a granularity that is not a time grain",
            model: "marts.fct_orders",
            semantic: map(&[(
                "default_time_dimension",
                map(&[(
                    "ordered_at",
                    map(&[("granularity", Value::Str("fortnight"))]),
                )]),
            )]),
            keys: keys(&[], &[]),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic default_time_dimension has granularity 'fortnight' | granularity is one of second, minute, hour, day, week, month, quarter, year",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            semantic_summary(
                test_case.model,
                &test_case.semantic,
                &test_case.keys,
                &test_case.snapshot
            ),
            test_case.expected_summary,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_keys_and_snapshots_when_inheriting_entities_then_each_is_named_once_without_guessing() {
    let roles = || {
        keys(
            &["trade_id"],
            &[
                (&["buyer_id"], "__ref(\"dim_users\")", &["user_id"]),
                (&["seller_id"], "__ref(\"dim_users\")", &["user_id"]),
            ],
        )
    };
    let volume = || {
        map(&[(
            "total_volume",
            map(&[("agg", Value::Str("sum")), ("expr", Value::Str("amount"))]),
        )])
    };
    let test_cases = [
        SemanticModelTestCase {
            description: "two foreign keys to one model, each named in entities",
            model: "marts.fct_trades",
            semantic: map(&[
                (
                    "entities",
                    map(&[
                        ("buyer", map(&[("column", Value::Str("buyer_id"))])),
                        ("seller", map(&[("column", Value::Str("seller_id"))])),
                    ]),
                ),
                ("default_time_dimension", Value::Str("traded_at")),
                ("metrics", volume()),
            ]),
            keys: roles(),
            snapshot: no_snapshot(),
            expected_summary: "time=traded_at/-; dims=; metrics=total_volume:Aggregation { agg: \"sum\", expr: \"amount\" }; entities=fct_trades:primary(trade_id),buyer:foreign(buyer_id)->__ref(\"dim_users\")(user_id),seller:foreign(seller_id)->__ref(\"dim_users\")(user_id)",
        },
        SemanticModelTestCase {
            description: "two foreign keys to one model with no names",
            model: "marts.fct_trades",
            semantic: map(&[("metrics", volume())]),
            keys: roles(),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic has 2 foreign keys to __ref(\"dim_users\") ('buyer_id', 'seller_id'), so each needs an entity name | name them in semantic (entities (<role> (column buyer_id), <role> (column seller_id)))",
        },
        SemanticModelTestCase {
            description: "two foreign keys to one model with only one named",
            model: "marts.fct_trades",
            semantic: map(&[(
                "entities",
                map(&[("buyer", map(&[("column", Value::Str("buyer_id"))]))]),
            )]),
            keys: roles(),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic has 2 foreign keys to __ref(\"dim_users\") ('buyer_id', 'seller_id'), so each needs an entity name | name them in semantic (entities (<role> (column buyer_id), <role> (column seller_id)))",
        },
        SemanticModelTestCase {
            description: "a composite foreign key named by its columns",
            model: "marts.fct_orders",
            semantic: map(&[(
                "entities",
                map(&[(
                    "ship_to",
                    map(&[("columns", names(&["customer_id", "region"]))]),
                )]),
            )]),
            keys: keys(
                &[],
                &[(
                    &["customer_id", "region"],
                    "__ref(\"dim_addresses\")",
                    &["id", "region"],
                )],
            ),
            snapshot: no_snapshot(),
            expected_summary: "time=; dims=; metrics=; entities=ship_to:foreign(customer_id+region)->__ref(\"dim_addresses\")(id+region)",
        },
        SemanticModelTestCase {
            description: "two composite foreign keys to one model, whose hint names them as column lists",
            model: "marts.fct_shipments",
            semantic: map(&[("dimensions", names(&["carrier"]))]),
            keys: keys(
                &[],
                &[
                    (
                        &["from_id", "from_region"],
                        "__ref(\"dim_addresses\")",
                        &["id", "region"],
                    ),
                    (
                        &["to_id", "to_region"],
                        "__ref(\"dim_addresses\")",
                        &["id", "region"],
                    ),
                ],
            ),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic has 2 foreign keys to __ref(\"dim_addresses\") ('from_id+from_region', 'to_id+to_region'), so each needs an entity name | name them in semantic (entities (<role> (columns [from_id, from_region]), <role> (columns [to_id, to_region])))",
        },
        SemanticModelTestCase {
            description: "entity columns match declared keys whatever their case",
            model: "marts.fct_trades",
            semantic: map(&[(
                "entities",
                map(&[
                    ("buyer", map(&[("column", Value::Str("buyer_id"))])),
                    ("seller", map(&[("column", Value::Str("SELLER_ID"))])),
                ]),
            )]),
            keys: keys(
                &[],
                &[
                    (&["Buyer_ID"], "__ref(\"dim_users\")", &["user_id"]),
                    (&["seller_id"], "__ref(\"dim_users\")", &["user_id"]),
                ],
            ),
            snapshot: no_snapshot(),
            expected_summary: "time=; dims=; metrics=; entities=buyer:foreign(Buyer_ID)->__ref(\"dim_users\")(user_id),seller:foreign(seller_id)->__ref(\"dim_users\")(user_id)",
        },
        SemanticModelTestCase {
            description: "a misspelt role is reported as the column no key declares, not as a missing name",
            model: "marts.fct_trades",
            semantic: map(&[(
                "entities",
                map(&[
                    ("buyer", map(&[("column", Value::Str("buyer_id"))])),
                    ("seller", map(&[("column", Value::Str("sellr_id"))])),
                ]),
            )]),
            keys: roles(),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic entity 'seller' names 'sellr_id', which no foreign key declares | entities only name foreign keys declared with references or keys (foreign [...])",
        },
        SemanticModelTestCase {
            description: "two names for one foreign key",
            model: "marts.fct_trades",
            semantic: map(&[(
                "entities",
                map(&[
                    ("buyer", map(&[("column", Value::Str("buyer_id"))])),
                    ("payer", map(&[("column", Value::Str("buyer_id"))])),
                    ("seller", map(&[("column", Value::Str("seller_id"))])),
                ]),
            )]),
            keys: roles(),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic entities 'buyer' and 'payer' name the same foreign key | give each foreign key one name",
        },
        SemanticModelTestCase {
            description: "an entity name for a column that is not a foreign key",
            model: "marts.fct_orders",
            semantic: map(&[(
                "entities",
                map(&[("buyer", map(&[("column", Value::Str("buyer_id"))]))]),
            )]),
            keys: keys(&["order_id"], &[]),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic entity 'buyer' names 'buyer_id', which no foreign key declares | entities only name foreign keys declared with references or keys (foreign [...])",
        },
        SemanticModelTestCase {
            description: "a self-reference, whose foreign entity takes the model's own name",
            model: "marts.employees",
            semantic: map(&[("dimensions", names(&["title"]))]),
            keys: keys(
                &["employee_id"],
                &[(&["manager_id"], "__ref(\"employees\")", &["employee_id"])],
            ),
            snapshot: no_snapshot(),
            expected_summary: "/project/models/fct_orders.sql model semantic has two entities named 'employees' | name one of them in semantic (entities (<role> (column <name>)))",
        },
        SemanticModelTestCase {
            description: "a self-reference with its role named",
            model: "marts.employees",
            semantic: map(&[(
                "entities",
                map(&[("manager", map(&[("column", Value::Str("manager_id"))]))]),
            )]),
            keys: keys(
                &["employee_id"],
                &[(&["manager_id"], "__ref(\"employees\")", &["employee_id"])],
            ),
            snapshot: no_snapshot(),
            expected_summary: "time=; dims=; metrics=; entities=employees:primary(employee_id),manager:foreign(manager_id)->__ref(\"employees\")(employee_id)",
        },
        SemanticModelTestCase {
            description: "a snapshot with the default validity columns",
            model: "marts.dim_customers_history",
            semantic: map(&[("dimensions", names(&["plan_tier"]))]),
            keys: keys(&[], &[]),
            snapshot: [
                Value::Str("snapshot"),
                Value::Str("customer_id"),
                Value::Null,
                Value::Null,
            ],
            expected_summary: "time=; dims=plan_tier; metrics=; entities=dim_customers_history:natural(customer_id)[valid_from,valid_to)",
        },
        SemanticModelTestCase {
            description: "a snapshot with a composite unique key and its own validity columns",
            model: "marts.dim_customers_history",
            semantic: map(&[("dimensions", names(&["plan_tier"]))]),
            keys: keys(&[], &[]),
            snapshot: [
                Value::Str("snapshot"),
                names(&["customer_id", "region"]),
                Value::Str("effective_from"),
                Value::Str("effective_to"),
            ],
            expected_summary: "time=; dims=plan_tier; metrics=; entities=dim_customers_history:natural(customer_id+region)[effective_from,effective_to)",
        },
        SemanticModelTestCase {
            description: "an incremental model's unique key, which is not a point-in-time key",
            model: "marts.dim_customers",
            semantic: map(&[("dimensions", names(&["region"]))]),
            keys: keys(&["customer_id"], &[]),
            snapshot: [
                Value::Str("incremental"),
                Value::Str("customer_id"),
                Value::Null,
                Value::Null,
            ],
            expected_summary: "time=; dims=region; metrics=; entities=dim_customers:primary(customer_id)",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            semantic_summary(
                test_case.model,
                &test_case.semantic,
                &test_case.keys,
                &test_case.snapshot
            ),
            test_case.expected_summary,
            "{}",
            test_case.description
        );
    }
}
