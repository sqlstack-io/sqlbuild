//! Each background statement does the same work on a store with months of history as on a young one. Seeding millions of events takes minutes, so these run in the control store load gate, which sets `SQLBUILD_TEST_LOAD_GATE`.

use crate::control_store::tests::aged_store::helpers::{
    POSTGRES_AGED_STORE, SQLITE_AGED_STORE, aged_store, platform_retention_cost,
};
use crate::control_store::tests::aged_store::test_types::PlatformRetentionCostTestCase;
use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;

/// Set by the control store load gate.
const GATE_VARIABLE: &str = "SQLBUILD_TEST_LOAD_GATE";

#[test]
fn given_10_expired_heartbeats_and_alerts_among_100k_or_5m_history_events_when_platform_retention_runs_then_its_work_stays_flat_and_no_plan_reads_the_events_whole()
 {
    let Ok(_) = std::env::var(GATE_VARIABLE) else {
        eprintln!("skipped: the control store load gate runs this with {GATE_VARIABLE} set");
        return;
    };
    let test_cases = [
        PlatformRetentionCostTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            dialect: &SQLITE_AGED_STORE,
            history: (100_000, 5_000_000),
            expired: (10, 10),
            expected_most_growth_percent: 150,
            expected_expired_left: 0,
        },
        PlatformRetentionCostTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            dialect: &POSTGRES_AGED_STORE,
            history: (100_000, 5_000_000),
            expired: (10, 10),
            expected_most_growth_percent: 150,
            expected_expired_left: 0,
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
                platform_retention_cost(aged).await
            })
        };
        let (narrow, narrow_turn, narrow_expired, narrow_history) = measure(test_case.history.0);
        let (wide, wide_turn, wide_expired, wide_history) = measure(test_case.history.1);
        assert_eq!(
            (narrow_expired, wide_expired),
            (
                test_case.expected_expired_left,
                test_case.expected_expired_left
            ),
            "{}: retention deletes every expired heartbeat and alert",
            test_case.description
        );
        assert_eq!(
            (narrow_history, wide_history),
            test_case.history,
            "{}: retention keeps every history event",
            test_case.description
        );
        for (narrow, wide) in narrow.iter().zip(&wide) {
            assert_eq!(
                wide.full_scans,
                Vec::<String>::new(),
                "{}: {} reads recall_events through an index condition",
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
            wide_turn <= narrow_turn.max(1) * test_case.expected_most_growth_percent / 100,
            "{}: the costliest retention writer turn took {wide_turn} SQLite VM steps among {} history events and {narrow_turn} among {}",
            test_case.description,
            test_case.history.1,
            test_case.history.0
        );
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}
