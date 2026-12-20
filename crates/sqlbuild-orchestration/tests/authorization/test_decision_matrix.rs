//! Every person decision stays exactly as it was: each action for each built-in role, assignment scope, request scope, node set and custom role, and the audit and resolved grants it stores.

use crate::authorization::tests::matrix_extended::extended_matrix;
use crate::authorization::tests::matrix_helpers::decision_matrix;
use crate::authorization::tests::test_types::DecisionMatrixTestCase;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::store_migrations::main::migrate_store::migrate_store;

#[test]
fn given_every_role_scope_and_action_when_a_person_asks_then_each_decision_and_its_stored_audit_stay_the_same()
 {
    let test_cases = [
        DecisionMatrixTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_matrix: include_str!("matrix/decision_matrix_sqlite.txt"),
        },
        DecisionMatrixTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_matrix: include_str!("matrix/decision_matrix_postgres.txt"),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            migrate_store(&fixture.store).await.expect("migrate");
            let matrix = decision_matrix(&fixture.store).await;
            assert_eq!(
                matrix, test_case.expected_matrix,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_groups_disabled_people_service_accounts_and_several_custom_roles_when_a_person_asks_then_each_decision_and_its_stored_audit_stay_the_same()
 {
    let test_cases = [
        DecisionMatrixTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_matrix: include_str!("matrix/extended_matrix_sqlite.txt"),
        },
        DecisionMatrixTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_matrix: include_str!("matrix/extended_matrix_postgres.txt"),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            migrate_store(&fixture.store).await.expect("migrate");
            let matrix = extended_matrix(&fixture.store).await;
            assert_eq!(
                matrix, test_case.expected_matrix,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
