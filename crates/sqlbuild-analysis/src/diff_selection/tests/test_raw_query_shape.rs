use crate::diff_selection::main::raw_query_shape::raw_query_shape;
use crate::diff_selection::tests::test_types::RawQueryLocksTestCase;

#[test]
fn given_a_locking_clause_at_any_depth_when_reading_a_raw_query_then_it_writes_or_locks() {
    let test_cases = [
        RawQueryLocksTestCase {
            description: "plain read",
            dialect: "postgres",
            sql: "SELECT order_id FROM orders",
            expected_writes_or_locks: false,
        },
        RawQueryLocksTestCase {
            description: "lock on the root select",
            dialect: "postgres",
            sql: "SELECT order_id FROM orders FOR UPDATE",
            expected_writes_or_locks: true,
        },
        RawQueryLocksTestCase {
            description: "lock in a derived table",
            dialect: "postgres",
            sql: "SELECT * FROM (SELECT order_id FROM orders FOR UPDATE) AS locked",
            expected_writes_or_locks: true,
        },
        RawQueryLocksTestCase {
            description: "lock in a CTE",
            dialect: "postgres",
            sql: "WITH locked AS (SELECT order_id FROM orders FOR SHARE) SELECT * FROM locked",
            expected_writes_or_locks: true,
        },
        RawQueryLocksTestCase {
            description: "lock in a set-operation branch",
            dialect: "postgres",
            sql: "SELECT order_id FROM customers UNION ALL (SELECT order_id FROM orders FOR UPDATE)",
            expected_writes_or_locks: true,
        },
        RawQueryLocksTestCase {
            description: "lock in a scalar subquery",
            dialect: "postgres",
            sql: "SELECT (SELECT max(order_id) FROM (SELECT order_id FROM orders FOR NO KEY UPDATE) AS o) AS top_order",
            expected_writes_or_locks: true,
        },
    ];
    for test_case in test_cases {
        let shape = raw_query_shape(test_case.sql, test_case.dialect)
            .unwrap_or_else(|reason| panic!("{}: {reason}", test_case.description));
        assert_eq!(
            shape.writes_or_locks, test_case.expected_writes_or_locks,
            "{}",
            test_case.description
        );
    }
}
