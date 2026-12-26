//! A catalog page's old-name views come from the mirror: every recorded step of each move whose old name is in that namespace, and nothing of other namespaces.

use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;
use crate::warehouse_metadata::tests::helpers::compatibility_answer;
use crate::warehouse_metadata::tests::test_types::CompatibilityViewsTestCase;

#[test]
fn given_moves_out_of_two_schemas_when_a_catalog_page_asks_for_its_old_name_views_then_only_moves_out_of_that_schema_come_back()
 {
    let legacy_steps: &[&str] = &[
        "view-customers-required",
        "view-orders-created",
        "view-orders-required",
    ];
    let test_cases = [
        CompatibilityViewsTestCase {
            description: "SQLite: the legacy page gets both of its moves in any letter case",
            backend: Backend::Sqlite,
            namespace: "Legacy",
            expected_moves: &["move-customers", "move-orders"],
            expected_steps: legacy_steps,
        },
        CompatibilityViewsTestCase {
            description: "SQLite: the staging page gets only its own move",
            backend: Backend::Sqlite,
            namespace: "staging",
            expected_moves: &["move-staging-orders"],
            expected_steps: &["view-staging-orders"],
        },
        CompatibilityViewsTestCase {
            description: "SQLite: main, which holds the state tables but no old names, gets none",
            backend: Backend::Sqlite,
            namespace: "main",
            expected_moves: &[],
            expected_steps: &[],
        },
        CompatibilityViewsTestCase {
            description: "PostgreSQL: the legacy page gets both of its moves in any letter case",
            backend: Backend::Postgres,
            namespace: "Legacy",
            expected_moves: &["move-customers", "move-orders"],
            expected_steps: legacy_steps,
        },
        CompatibilityViewsTestCase {
            description: "PostgreSQL: the staging page gets only its own move",
            backend: Backend::Postgres,
            namespace: "staging",
            expected_moves: &["move-staging-orders"],
            expected_steps: &["view-staging-orders"],
        },
        CompatibilityViewsTestCase {
            description: "PostgreSQL: main, which holds the state tables but no old names, gets none",
            backend: Backend::Postgres,
            namespace: "main",
            expected_moves: &[],
            expected_steps: &[],
        },
    ];
    for test_case in test_cases {
        let Some((moves, steps)) =
            run(compatibility_answer(test_case.backend, test_case.namespace))
        else {
            continue;
        };
        assert_eq!(
            moves, test_case.expected_moves,
            "{}: moves",
            test_case.description
        );
        assert_eq!(
            steps, test_case.expected_steps,
            "{}: steps",
            test_case.description
        );
    }
}
