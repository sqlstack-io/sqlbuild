use crate::audits::main::key_audit_name::key_audit_name;
use crate::audits::models::ArgumentValue;
use crate::audits::tests::test_types::KeyAuditNameTestCase;

#[test]
fn given_model_level_key_audits_when_naming_then_each_column_set_and_target_gets_its_own_name() {
    let list = |names: &[&str]| {
        ArgumentValue::List(
            names
                .iter()
                .map(|name| ArgumentValue::Text((*name).to_owned()))
                .collect(),
        )
    };
    let text = |value: &str| ArgumentValue::Text(value.to_owned());
    let relationships = |target: &str, fields: &[&str]| {
        vec![
            ("columns".to_owned(), list(&["region", "customer_id"])),
            ("to".to_owned(), text(target)),
            ("fields".to_owned(), list(fields)),
        ]
    };
    let test_cases = [
        KeyAuditNameTestCase {
            description: "unique over columns is named after them",
            definition: ("unique", true),
            arguments: vec![("columns".to_owned(), list(&["region", "order_id"]))],
            expected_name: Some("unique__region__order_id"),
        },
        KeyAuditNameTestCase {
            description: "relationships adds its target",
            definition: ("relationships", true),
            arguments: relationships("__ref(\"customers\")", &["Region", "customer_id"]),
            expected_name: Some("relationships__region__customer_id__customers"),
        },
        KeyAuditNameTestCase {
            description: "the same columns to another target get another name",
            definition: ("relationships", true),
            arguments: relationships("__ref(\"accounts\")", &["region", "customer_id"]),
            expected_name: Some("relationships__region__customer_id__accounts"),
        },
        KeyAuditNameTestCase {
            description: "fields that differ from the columns are added",
            definition: ("relationships", true),
            arguments: relationships("__source(\"crm\", \"customers\")", &["region", "id"]),
            expected_name: Some("relationships__region__customer_id__crm__customers__region__id"),
        },
        KeyAuditNameTestCase {
            description: "a column-level unique keeps its own name",
            definition: ("unique", true),
            arguments: Vec::new(),
            expected_name: None,
        },
        KeyAuditNameTestCase {
            description: "a project audit with columns keeps its own name",
            definition: ("unique", false),
            arguments: vec![("columns".to_owned(), list(&["region", "order_id"]))],
            expected_name: None,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            key_audit_name(test_case.definition, &test_case.arguments).as_deref(),
            test_case.expected_name,
            "{}",
            test_case.description
        );
    }
}
