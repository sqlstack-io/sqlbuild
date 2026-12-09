use crate::header_metadata::tests::helpers::{key_audits_summary, map, names};
use crate::header_metadata::tests::test_types::KeyAuditsTestCase;
use crate::tests::test_types::Value;

#[test]
fn given_declared_keys_when_attaching_audits_then_each_runs_once_at_error_severity() {
    let primary = || map(&[("key", Value::Str("primary"))]);
    let plain = || map(&[]);
    let customers = || Value::Str("__ref(\"customers\")");
    let test_cases = [
        KeyAuditsTestCase {
            description: "a single primary key column becomes not null with not_null and unique",
            columns: map(&[("order_id", primary())]),
            audits: Value::Null,
            keys: Value::Null,
            expected_audits: "order_id Bool(false) not_null:@error,unique:@error | ",
        },
        KeyAuditsTestCase {
            description: "authored not_null and unique at warn are raised to error, not repeated",
            columns: map(&[(
                "order_id",
                map(&[
                    ("key", Value::Str("primary")),
                    (
                        "audits",
                        Value::List(vec![
                            map(&[("not_null", map(&[("severity", Value::Str("warn"))]))]),
                            Value::Str("unique"),
                        ]),
                    ),
                ]),
            )]),
            audits: Value::Null,
            keys: Value::Null,
            expected_audits: "order_id Bool(false) not_null:@error,unique:@error | ",
        },
        KeyAuditsTestCase {
            description: "a column foreign key adds relationships, reusing an authored one",
            columns: map(&[
                (
                    "customer_id",
                    map(&[
                        (
                            "references",
                            map(&[("to", customers()), ("field", Value::Str("id"))]),
                        ),
                        (
                            "audits",
                            Value::List(vec![map(&[(
                                "relationships",
                                map(&[
                                    ("to", Value::Str("__ref( \"customers\" )")),
                                    ("field", Value::Str("ID")),
                                ]),
                            )])]),
                        ),
                    ]),
                ),
                (
                    "region",
                    map(&[(
                        "references",
                        map(&[
                            ("to", Value::Str("__seed(\"regions\")")),
                            ("field", Value::Str("code")),
                        ]),
                    )]),
                ),
            ]),
            audits: Value::Null,
            keys: Value::Null,
            expected_audits: "customer_id - relationships:to+field@error | region - relationships:to+field@error | ",
        },
        KeyAuditsTestCase {
            description: "a composite key gets not_null per column and one combined check each",
            columns: map(&[
                ("order_id", plain()),
                ("line_no", plain()),
                ("customer_id", plain()),
                ("region", plain()),
            ]),
            audits: Value::Null,
            keys: map(&[
                ("primary", names(&["order_id", "line_no"])),
                (
                    "foreign",
                    Value::List(vec![map(&[
                        ("columns", names(&["customer_id", "region"])),
                        ("to", customers()),
                        ("fields", names(&["id", "region_code"])),
                    ])]),
                ),
            ]),
            expected_audits: "order_id Bool(false) not_null:@error | line_no Bool(false) not_null:@error | customer_id -  | region -  | unique:columns@error,relationships:columns+to+fields@error",
        },
        KeyAuditsTestCase {
            description: "a model audit naming the key in another case backs it; other fields do not",
            columns: map(&[
                ("order_id", plain()),
                ("line_no", plain()),
                ("customer_id", plain()),
                ("region", plain()),
            ]),
            audits: Value::List(vec![
                map(&[(
                    "unique",
                    map(&[
                        ("columns", names(&["Order_ID", "LINE_NO"])),
                        ("severity", Value::Str("warn")),
                    ]),
                )]),
                map(&[(
                    "relationships",
                    map(&[
                        ("columns", names(&["customer_id", "region"])),
                        ("to", customers()),
                        ("fields", names(&["id", "region"])),
                    ]),
                )]),
            ]),
            keys: map(&[
                ("primary", names(&["order_id", "line_no"])),
                (
                    "foreign",
                    Value::List(vec![map(&[
                        ("columns", names(&["customer_id", "region"])),
                        ("to", customers()),
                        ("fields", names(&["id", "region_code"])),
                    ])]),
                ),
            ]),
            expected_audits: "order_id Bool(false) not_null:@error | line_no Bool(false) not_null:@error | customer_id -  | region -  | unique:columns@error,relationships:columns+to+fields,relationships:columns+to+fields@error",
        },
        KeyAuditsTestCase {
            description: "an audit with thresholds cannot back a key",
            columns: map(&[(
                "order_id",
                map(&[
                    ("key", Value::Str("primary")),
                    (
                        "audits",
                        Value::List(vec![map(&[(
                            "unique",
                            map(&[(
                                "thresholds",
                                map(&[("warn", map(&[("above", Value::Int(1))]))]),
                            )]),
                        )])]),
                    ),
                ]),
            )]),
            audits: Value::Null,
            keys: Value::Null,
            expected_audits: "/project/models/orders.sql model audit 'unique' on column 'order_id' backs a declared key, so it cannot set thresholds; remove them",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            key_audits_summary(&test_case.columns, &test_case.audits, &test_case.keys),
            test_case.expected_audits,
            "{}",
            test_case.description
        );
    }
}
