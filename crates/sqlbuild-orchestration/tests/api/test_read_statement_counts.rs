//! A production-sized target's run, acknowledgement, timeline, cost and group run node reads issue store statements that do not grow per run, job, schedule or row.

use uuid::Uuid;

use crate::api::tests::statement_counts_helpers::production_target;
use crate::api::tests::test_types::StatementCountTestCase;
use crate::api::tests::warehouse_history_helpers::seed_target;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::rows;
use dagnet_auth::credentials::models::AuditContext;

/// Each read's store statements over this target; one query per run, acknowledgement, tick or cost row would add hundreds.
// The runs listing and the timeline each read started group runs' live node counts in one statement.
// Reads that show run variables check view on the target's current nodes first: two statements each, four on the timeline.
// The timeline's trigger list reads the current snapshot's declarations document for each trigger's source: two more.
const BUDGETS: [(&str, usize); 13] = [
    ("run acknowledgement write", 10),
    ("condition acknowledgement write", 8),
    ("run acknowledgement list", 5),
    ("condition acknowledgement list", 5),
    ("runs listing", 11),
    ("queue listing", 32),
    ("timeline", 37),
    ("cost summary", 5),
    ("group run nodes", 8),
    ("group run node changes", 8),
    ("run family", 10),
    ("settled run family", 8),
    ("ad-hoc run check", 11),
];

#[test]
fn given_a_production_sized_target_when_a_person_reads_runs_acknowledgements_the_timeline_and_costs_then_statements_do_not_grow_per_row()
 {
    let test_cases = [
        StatementCountTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_budgets: BUDGETS,
        },
        StatementCountTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_budgets: BUDGETS,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture_store) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture_store.store;
            let (location, session_id) = seed_target(store).await;
            let context = AuditContext {
                actor: "orders-admin".into(),
                granting_role: "orders-admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin: Uuid = serde_json::from_value(
                rows(
                    store,
                    "SELECT principal_id FROM sqb_principals WHERE name='orders-admin'",
                    vec![],
                )
                .await[0]["principal_id"]
                    .clone(),
            )
            .expect("administrator");
            let person = (&context, admin);
            let scope = (location, "development");
            let counts = production_target(store, (person, scope), session_id).await;
            assert!(
                test_case
                    .expected_budgets
                    .iter()
                    .all(|(read, budget)| counts[read] <= *budget),
                "{}: reads take 100 or more rows per statement, and writes do not read per existing row; \
                 statements {counts:?}, budgets {:?}",
                test_case.description,
                test_case.expected_budgets
            );
            close_test_store(fixture_store).await;
        });
    }
}
