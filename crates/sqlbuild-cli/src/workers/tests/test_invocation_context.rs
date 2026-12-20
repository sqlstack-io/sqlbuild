//! The invocation context a worker hands its `sqb location execute` names the group run and retry its run belongs to.

use sqlbuild_core::process_environment::constants::INVOCATION_CONTEXT_ENV;

use crate::workers::_helpers::invocation::environment;
use crate::workers::tests::helpers::run_claim;
use crate::workers::tests::test_types::InvocationContextTestCase;

#[test]
fn given_a_claimed_run_when_its_worker_starts_then_the_context_names_its_group_run_and_retry() {
    let test_cases = [
        InvocationContextTestCase {
            description: "a group member the group retried automatically keeps its group run and names the retry",
            request: serde_json::json!({
                "parent_run_id": "00000000-0000-0000-0000-000000000009",
                "retry": {"attempt": 2, "not_before": "2026-12-10T00:00:00Z"},
                "member_attempt": 3
            }),
            expected_group_run_id: Some("00000000-0000-0000-0000-000000000009"),
            expected_retry_number: Some(2),
        },
        InvocationContextTestCase {
            description: "a group member's first try names its group run and no retry",
            request: serde_json::json!({"parent_run_id": "00000000-0000-0000-0000-000000000009"}),
            expected_group_run_id: Some("00000000-0000-0000-0000-000000000009"),
            expected_retry_number: None,
        },
        InvocationContextTestCase {
            description: "a run outside a group names neither",
            request: serde_json::json!({}),
            expected_group_run_id: None,
            expected_retry_number: None,
        },
    ];

    for test_case in test_cases {
        let claim = run_claim(&test_case.request);
        let [_, (name, value)] = environment(&claim, "token");
        let context: serde_json::Value = serde_json::from_str(&value).expect("the context is JSON");
        let integration = &context["integration"];
        assert_eq!(
            (
                name,
                integration["run_id"].as_str(),
                integration["group_run_id"].as_str(),
                integration["retry_number"].as_u64(),
            ),
            (
                INVOCATION_CONTEXT_ENV,
                Some("00000000-0000-0000-0000-000000000002"),
                test_case.expected_group_run_id,
                test_case.expected_retry_number,
            ),
            "{}",
            test_case.description
        );
    }
}
