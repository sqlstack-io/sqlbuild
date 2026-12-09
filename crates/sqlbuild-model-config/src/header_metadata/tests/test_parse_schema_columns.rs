use crate::header_metadata::tests::helpers::{key_summary, map, schema_column_summary};
use crate::header_metadata::tests::test_types::SchemaColumnsTestCase;
use crate::tests::test_types::Value;

#[test]
fn given_schema_columns_when_parsing_then_required_columns_and_model_only_keys_are_enforced() {
    let test_cases = [
        SchemaColumnsTestCase {
            description: "declared columns keep authored order",
            columns: map(&[("order_id", map(&[])), ("amount", map(&[]))]),
            expected_summary: "order_id,amount",
        },
        SchemaColumnsTestCase {
            description: "absent columns fail when columns are required",
            columns: Value::Null,
            expected_summary: "/project/schemas/orders.sql schema 'orders' must declare at least one column",
        },
        SchemaColumnsTestCase {
            description: "an empty mapping fails when columns are required",
            columns: Value::Map(Vec::new()),
            expected_summary: "/project/schemas/orders.sql schema 'orders' must declare at least one column",
        },
        SchemaColumnsTestCase {
            description: "migrate_from is a model-only key",
            columns: map(&[("order_id", map(&[("migrate_from", Value::Str("id"))]))]),
            expected_summary: "/project/schemas/orders.sql schema 'orders' column 'order_id' has unknown metadata keys: migrate_from",
        },
        SchemaColumnsTestCase {
            description: "declared keys are model-only keys",
            columns: map(&[(
                "order_id",
                map(&[
                    ("key", Value::Str("primary")),
                    ("references", Value::Str("__ref(\"customers\")")),
                ]),
            )]),
            expected_summary: "/project/schemas/orders.sql schema 'orders' column 'order_id' has unknown metadata keys: key, references",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            schema_column_summary(&test_case.columns),
            test_case.expected_summary,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_column_keys_when_parsing_then_primary_and_references_are_read_or_refused() {
    let reference = |to: &'static str, field: &'static str| {
        map(&[("to", Value::Str(to)), ("field", Value::Str(field))])
    };
    let test_cases = [
        SchemaColumnsTestCase {
            description: "a primary key and a foreign key on different columns",
            columns: map(&[
                ("order_id", map(&[("key", Value::Str("primary"))])),
                (
                    "customer_id",
                    map(&[("references", reference("__ref(\"customers\")", "id"))]),
                ),
            ]),
            expected_summary: "order_id primary,customer_id -> __ref(\"customers\").id",
        },
        SchemaColumnsTestCase {
            description: "key takes only primary",
            columns: map(&[("order_id", map(&[("key", Value::Str("unique"))]))]),
            expected_summary: "/project/models/orders.sql model column 'order_id' key must be primary",
        },
        SchemaColumnsTestCase {
            description: "a primary key column cannot be nullable",
            columns: map(&[(
                "order_id",
                map(&[
                    ("key", Value::Str("primary")),
                    ("nullable", Value::Bool(true)),
                ]),
            )]),
            expected_summary: "/project/models/orders.sql column 'order_id' cannot set nullable = true and key primary",
        },
        SchemaColumnsTestCase {
            description: "a target that is not a model, source or seed call",
            columns: map(&[(
                "customer_id",
                map(&[("references", reference("customers", "id"))]),
            )]),
            expected_summary: "/project/models/orders.sql model column 'customer_id' references must be (to __ref(\"...\"), field \"...\") naming a model, source or seed",
        },
        SchemaColumnsTestCase {
            description: "references without a field",
            columns: map(&[(
                "customer_id",
                map(&[(
                    "references",
                    map(&[("to", Value::Str("__seed(\"customers\")"))]),
                )]),
            )]),
            expected_summary: "/project/models/orders.sql model column 'customer_id' references must be (to __ref(\"...\"), field \"...\") naming a model, source or seed",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            key_summary(&test_case.columns),
            test_case.expected_summary,
            "{}",
            test_case.description
        );
    }
}
