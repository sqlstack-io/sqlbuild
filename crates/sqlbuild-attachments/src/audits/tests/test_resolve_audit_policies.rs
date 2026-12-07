use crate::audits::main::resolve_audit_policies::resolve_audit_policies;
use crate::audits::tests::test_types::AuditPoliciesTestCase;

#[test]
fn given_singular_audit_policies_when_resolving_then_the_header_wins_and_run_scope_defaults_to_final() {
    let test_cases = [
        AuditPoliciesTestCase {
            description: "nothing authored runs once, after every batch",
            severity: (None, None),
            run_scope: None,
            expected_policies: Ok(("error", "final")),
        },
        AuditPoliciesTestCase {
            description: "an instance severity overrides the project default",
            severity: (Some("warn"), Some("error")),
            run_scope: None,
            expected_policies: Ok(("warn", "final")),
        },
        AuditPoliciesTestCase {
            description: "a header asking for per-batch runs gets them",
            severity: (None, Some("warn")),
            run_scope: Some("delta_and_final"),
            expected_policies: Ok(("warn", "delta_and_final")),
        },
        AuditPoliciesTestCase {
            description: "an unknown instance run scope is rejected",
            severity: (None, None),
            run_scope: Some("always"),
            expected_policies: Err(
                "unknown audit run_scope 'always'; valid values: delta_and_final, final",
            ),
        },
    ];

    for test_case in test_cases {
        let (instance, default) = test_case.severity;
        assert_eq!(
            resolve_audit_policies((instance, default, "audit 'floor'"), test_case.run_scope)
                .as_ref()
                .map(|(severity, run_scope)| (*severity, run_scope.as_str()))
                .map_err(String::as_str),
            test_case.expected_policies,
            "{}",
            test_case.description
        );
    }
}
