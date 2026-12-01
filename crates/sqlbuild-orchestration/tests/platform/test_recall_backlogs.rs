//! A target's Recall backlog is a problem while its newest delivery report says runs have waited over an hour; a pass that copies them clears it.

use chrono::{TimeDelta, Utc};
use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::platform::_helpers::health::problems::location_problems;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::models::{LocationFact, LocationHealth, LocationHealthReport};
use crate::platform::tests::test_types::RecallBacklogTestCase;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::migrate_store::migrate_store;
use crate::store::models::TransactionMode;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_recall_delivery_reports_when_problems_are_read_then_only_a_backlog_older_than_an_hour_is_one()
 {
    let test_cases = [
        RecallBacklogTestCase {
            description: "SQLite: runs that waited two hours while the store refused writes",
            backend: Backend::Sqlite,
            reports: vec![(2, 120, Some("the Recall store is read-only"))],
            expected_backlog: Some((2, Some("the Recall store is read-only"))),
        },
        RecallBacklogTestCase {
            description: "SQLite: a run that finished ten minutes ago waits its turn",
            backend: Backend::Sqlite,
            reports: vec![(3, 10, None)],
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "SQLite: a newer pass that copied everything clears an older backlog",
            backend: Backend::Sqlite,
            reports: vec![(4, 180, Some("connection refused")), (0, 0, None)],
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "SQLite: a newer pass that failed before counting keeps the counted backlog",
            backend: Backend::Sqlite,
            reports: vec![
                (2, 120, Some("the Recall store is read-only")),
                (0, 0, Some("the delivery pass timed out")),
            ],
            expected_backlog: Some((2, Some("the Recall store is read-only"))),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: runs that waited two hours while the store refused writes",
            backend: Backend::Postgres,
            reports: vec![(2, 120, Some("the Recall store is read-only"))],
            expected_backlog: Some((2, Some("the Recall store is read-only"))),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a run that finished ten minutes ago waits its turn",
            backend: Backend::Postgres,
            reports: vec![(3, 10, None)],
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a newer pass that copied everything clears an older backlog",
            backend: Backend::Postgres,
            reports: vec![(4, 180, Some("connection refused")), (0, 0, None)],
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a newer pass that failed before counting keeps the counted backlog",
            backend: Backend::Postgres,
            reports: vec![
                (2, 120, Some("the Recall store is read-only")),
                (0, 0, Some("the delivery pass timed out")),
            ],
            expected_backlog: Some((2, Some("the Recall store is read-only"))),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            for (missing, minutes, error) in &test_case.reports {
                report_location_health(
                    store,
                    location,
                    &LocationHealthReport {
                        event_id: Uuid::now_v7(),
                        session_id: Uuid::now_v7(),
                        target: "development".into(),
                        health: LocationHealth::RecallDelivery {
                            missing: *missing,
                            oldest_missing_at: (*missing > 0)
                                .then(|| Utc::now() - TimeDelta::minutes(*minutes)),
                            delivered: 0,
                            error: error.map(str::to_owned),
                        },
                    },
                )
                .await
                .expect("report delivery pass");
            }
            let transaction = begin(store, TransactionMode::Read).await.expect("read");
            let (transaction, problems) =
                location_problems(transaction, Some((location, "development")))
                    .await
                    .expect("problems");
            commit(transaction).await.expect("commit");
            assert_eq!(
                problems
                    .recall_backlogs
                    .iter()
                    .map(|backlog| (backlog.missing, backlog.error.clone()))
                    .collect::<Vec<_>>(),
                test_case
                    .expected_backlog
                    .map(|(missing, error)| (missing, error.map(str::to_owned)))
                    .into_iter()
                    .collect::<Vec<_>>(),
                "{:?}: {}",
                test_case.backend,
                test_case.description
            );
            assert_eq!(
                problems.facts().contains(&LocationFact::RecallBacklog),
                test_case.expected_backlog.is_some(),
                "{:?}: {}",
                test_case.backend,
                test_case.description
            );
            let (transaction, other) = location_problems(
                begin(store, TransactionMode::Read).await.expect("read"),
                Some((location, "validation")),
            )
            .await
            .expect("other target");
            commit(transaction).await.expect("commit");
            assert!(
                other.recall_backlogs.is_empty(),
                "{}: another target's verdict is its own",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
