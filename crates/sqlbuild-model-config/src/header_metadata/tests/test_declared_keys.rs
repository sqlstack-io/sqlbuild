use crate::header_metadata::tests::helpers::{keys_summary, map, names};
use crate::header_metadata::tests::test_types::DeclaredKeysTestCase;
use crate::tests::test_types::Value;

#[test]
fn given_column_and_block_keys_when_combining_then_one_primary_key_and_every_foreign_key_remain() {
    let primary = || map(&[("key", Value::Str("primary"))]);
    let plain = || map(&[]);
    let test_cases = [
        DeclaredKeysTestCase {
            description: "a column-level primary key and foreign key",
            columns: map(&[
                ("order_id", primary()),
                (
                    "customer_id",
                    map(&[(
                        "references",
                        map(&[
                            ("to", Value::Str("__ref(\"customers\")")),
                            ("field", Value::Str("id")),
                        ]),
                    )]),
                ),
            ]),
            keys: Value::Null,
            inherited: &[],
            expected_keys: "primary=order_id fk=customer_id->__ref(\"customers\")(id)",
        },
        DeclaredKeysTestCase {
            description: "a composite primary and foreign key in the keys block keep their order",
            columns: map(&[
                ("order_id", plain()),
                ("line_no", plain()),
                ("customer_id", plain()),
                ("region", plain()),
            ]),
            keys: map(&[
                ("primary", names(&["line_no", "order_id"])),
                (
                    "foreign",
                    Value::List(vec![map(&[
                        ("columns", names(&["customer_id", "region"])),
                        ("to", Value::Str("__ref(\"customers\")")),
                        ("fields", names(&["id", "region_code"])),
                    ])]),
                ),
            ]),
            inherited: &[],
            expected_keys: "primary=line_no+order_id fk=customer_id+region->__ref(\"customers\")(id+region_code)",
        },
        DeclaredKeysTestCase {
            description: "key primary on two columns points to the keys block",
            columns: map(&[("order_id", primary()), ("line_no", primary())]),
            keys: Value::Null,
            inherited: &[],
            expected_keys: "/project/models/orders.sql model marks columns 'order_id', 'line_no' with key primary, but a table has one primary key | for a key over several columns, declare it once as keys (primary [order_id, line_no])",
        },
        DeclaredKeysTestCase {
            description: "a primary key declared on a column and in the keys block",
            columns: map(&[("order_id", primary()), ("line_no", plain())]),
            keys: map(&[("primary", names(&["order_id", "line_no"]))]),
            inherited: &[],
            expected_keys: "/project/models/orders.sql model declares its primary key twice: key primary on column 'order_id' and keys (primary [...]) | keep one of the two declarations",
        },
        DeclaredKeysTestCase {
            description: "a key column the table does not declare",
            columns: map(&[("order_id", plain())]),
            keys: map(&[("primary", names(&["order_id", "line_no"]))]),
            inherited: &[],
            expected_keys: "/project/models/orders.sql model keys primary names column 'line_no', which the table does not declare | ",
        },
        DeclaredKeysTestCase {
            description: "a primary key in a header that declares no columns",
            columns: map(&[]),
            keys: map(&[("primary", names(&["order_id", "line_no"]))]),
            inherited: &[],
            expected_keys: "/project/models/orders.sql model keys primary names column 'order_id', which the table does not declare | ",
        },
        DeclaredKeysTestCase {
            description: "a foreign key over columns the bound schema declares",
            columns: map(&[("order_id", plain())]),
            keys: map(&[(
                "foreign",
                Value::List(vec![map(&[
                    ("columns", names(&["region", "customer_id"])),
                    ("to", Value::Str("__ref(\"customers\")")),
                    ("fields", names(&["region", "id"])),
                ])]),
            )]),
            inherited: &["region", "customer_id"],
            expected_keys: "primary= fk=region+customer_id->__ref(\"customers\")(region+id)",
        },
        DeclaredKeysTestCase {
            description: "more columns than fields in a composite foreign key",
            columns: map(&[("customer_id", plain()), ("region", plain())]),
            keys: map(&[(
                "foreign",
                Value::List(vec![map(&[
                    ("columns", names(&["customer_id", "region"])),
                    ("to", Value::Str("__seed(\"customers\")")),
                    ("fields", names(&["id"])),
                ])]),
            )]),
            inherited: &[],
            expected_keys: "/project/models/orders.sql model keys foreign names 2 columns but 1 fields for __seed(\"customers\"); list one field for each column | ",
        },
        DeclaredKeysTestCase {
            description: "an unknown entry in the keys block",
            columns: map(&[("order_id", plain())]),
            keys: map(&[("unique", names(&["order_id"]))]),
            inherited: &[],
            expected_keys: "/project/models/orders.sql model keys has unknown entry 'unique'; it takes primary and foreign | ",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            keys_summary(&test_case.columns, &test_case.keys, test_case.inherited),
            test_case.expected_keys,
            "{}",
            test_case.description
        );
    }
}
