//! Each background statement does the same work on a store with months of history as on a young one. Seeding millions of events takes minutes, so these run in the control store load gate, which sets `SQLBUILD_TEST_LOAD_GATE`.

use crate::control_store::tests::aged_store::helpers::{
    POSTGRES_AGED_STORE, SQLITE_AGED_STORE, aged_store, retention_cost,
};
use crate::control_store::tests::aged_store::test_types::RetentionCostTestCase;
use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;

/// Set by the control store load gate.
const GATE_VARIABLE: &str = "SQLBUILD_TEST_LOAD_GATE";

/// Every paged retention deletion, SQLBuild's and DagNet's location history, in the order a pass runs them: each must be measured.
const BUDGETED_DELETIONS: [&str; 7] = [
    "pruning platform heartbeats",
    "pruning platform events",
    "pruning server requests",
    "pruning plan diffs",
    "pruning location work",
    "pruning location instances",
    "pruning sensor evaluations",
];

#[test]
fn given_10_expired_rows_of_each_kind_among_100k_or_5m_history_events_when_retention_runs_then_each_paged_delete_stays_flat_and_no_plan_reads_history_whole()
 {
    let Ok(_) = std::env::var(GATE_VARIABLE) else {
        eprintln!("skipped: the control store load gate runs this with {GATE_VARIABLE} set");
        return;
    };
    let test_cases = [
        RetentionCostTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            dialect: &SQLITE_AGED_STORE,
            history: (100_000, 5_000_000),
            expired: 10,
            expected_most_growth_percent: 150,
            expected_expired_left: [0, 0, 0, 0, 0, 0],
            expected_history_left: (
                [100_000, 20_000, 20_000, 20_000, 10, 20_000],
                [5_000_000, 1_000_000, 1_000_000, 1_000_000, 10, 1_000_000],
            ),
            expected_sampled_diffs: [1, 1, 0],
        },
        RetentionCostTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            dialect: &POSTGRES_AGED_STORE,
            history: (100_000, 5_000_000),
            expired: 10,
            expected_most_growth_percent: 150,
            expected_expired_left: [0, 0, 0, 0, 0, 0],
            expected_history_left: (
                [100_000, 20_000, 20_000, 20_000, 10, 20_000],
                [5_000_000, 1_000_000, 1_000_000, 1_000_000, 10, 1_000_000],
            ),
            expected_sampled_diffs: [1, 1, 0],
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let measure = |history: i64| {
            run(async {
                let aged = aged_store(
                    (test_case.backend, test_case.dialect),
                    history,
                    test_case.expired,
                )
                .await
                .expect("required backend");
                retention_cost(aged).await
            })
        };
        let narrow = measure(test_case.history.0);
        let wide = measure(test_case.history.1);
        assert_eq!(
            (narrow.expired_left, wide.expired_left),
            (
                test_case.expected_expired_left,
                test_case.expected_expired_left
            ),
            "{}: retention deletes every expired event, server request, plan, plan diff, location instance and sensor evaluation",
            test_case.description
        );
        assert_eq!(
            (narrow.history_left, wide.history_left),
            test_case.expected_history_left,
            "{}: retention keeps every history row",
            test_case.description
        );
        assert_eq!(
            (narrow.sampled_diffs, wide.sampled_diffs),
            (
                test_case.expected_sampled_diffs,
                test_case.expected_sampled_diffs
            ),
            "{}: the first and last history plans keep their diffs, and the expired plans' diffs are gone",
            test_case.description
        );
        assert_eq!(
            wide.statements
                .iter()
                .map(|statement| statement.name)
                .collect::<Vec<_>>(),
            BUDGETED_DELETIONS,
            "{}: every paged retention deletion is measured",
            test_case.description
        );
        for (narrow, wide) in narrow.statements.iter().zip(&wide.statements) {
            assert_eq!(
                wide.full_scans,
                Vec::<String>::new(),
                "{}: {} reads history through an index condition",
                test_case.description,
                wide.name
            );
            assert!(
                wide.work <= narrow.work.max(1) * test_case.expected_most_growth_percent / 100,
                "{}: {} did {} units of work among {} history events and {} among {}",
                test_case.description,
                wide.name,
                wide.work,
                test_case.history.1,
                narrow.work,
                test_case.history.0
            );
        }
        assert!(
            wide.costliest_turn
                <= narrow.costliest_turn.max(1) * test_case.expected_most_growth_percent / 100,
            "{}: the costliest retention writer turn took {} SQLite VM steps among {} history events and {} among {}",
            test_case.description,
            wide.costliest_turn,
            test_case.history.1,
            narrow.costliest_turn,
            test_case.history.0
        );
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}
