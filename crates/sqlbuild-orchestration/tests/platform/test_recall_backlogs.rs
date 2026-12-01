//! A target's Recall delivery is a problem while runs have waited over an hour or no pass has succeeded for an hour, however many other reports arrive; a pass that copies everything clears it.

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
use crate::store::main::query::query;
use crate::store::models::{Parameter, TransactionMode};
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
            reported_minutes_ago: 0,
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), true, Some("the Recall store is read-only"))),
        },
        RecallBacklogTestCase {
            description: "SQLite: a run that finished ten minutes ago waits its turn",
            backend: Backend::Sqlite,
            reports: vec![(3, 10, None)],
            reported_minutes_ago: 0,
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "SQLite: a newer pass that copied everything clears an older backlog",
            backend: Backend::Sqlite,
            reports: vec![(4, 180, Some("connection refused")), (0, 0, None)],
            reported_minutes_ago: 0,
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "SQLite: a newer pass that failed before counting keeps the counted backlog",
            backend: Backend::Sqlite,
            reports: vec![
                (2, 120, Some("the Recall store is read-only")),
                (0, 0, Some("the delivery pass timed out")),
            ],
            reported_minutes_ago: 0,
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), true, Some("the delivery pass timed out"))),
        },
        RecallBacklogTestCase {
            description: "SQLite: a target failing from its first pass for two hours stays listed after a thousand newer reports",
            backend: Backend::Sqlite,
            reports: vec![
                (0, 0, Some("the server refused the listing")),
                (0, 0, Some("the server refused the listing")),
            ],
            reported_minutes_ago: 120,
            later_reports_elsewhere: 1001,
            expected_backlog: Some((None, true, Some("the server refused the listing"))),
        },
        RecallBacklogTestCase {
            description: "SQLite: a target failing from its first pass ten minutes ago is not listed yet",
            backend: Backend::Sqlite,
            reports: vec![(0, 0, Some("the server refused the listing"))],
            reported_minutes_ago: 10,
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: runs that waited two hours while the store refused writes",
            backend: Backend::Postgres,
            reports: vec![(2, 120, Some("the Recall store is read-only"))],
            reported_minutes_ago: 0,
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), true, Some("the Recall store is read-only"))),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a run that finished ten minutes ago waits its turn",
            backend: Backend::Postgres,
            reports: vec![(3, 10, None)],
            reported_minutes_ago: 0,
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a newer pass that copied everything clears an older backlog",
            backend: Backend::Postgres,
            reports: vec![(4, 180, Some("connection refused")), (0, 0, None)],
            reported_minutes_ago: 0,
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a newer pass that failed before counting keeps the counted backlog",
            backend: Backend::Postgres,
            reports: vec![
                (2, 120, Some("the Recall store is read-only")),
                (0, 0, Some("the delivery pass timed out")),
            ],
            reported_minutes_ago: 0,
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), true, Some("the delivery pass timed out"))),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a target failing from its first pass for two hours stays listed after a thousand newer reports",
            backend: Backend::Postgres,
            reports: vec![
                (0, 0, Some("the server refused the listing")),
                (0, 0, Some("the server refused the listing")),
            ],
            reported_minutes_ago: 120,
            later_reports_elsewhere: 1001,
            expected_backlog: Some((None, true, Some("the server refused the listing"))),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a target failing from its first pass ten minutes ago is not listed yet",
            backend: Backend::Postgres,
            reports: vec![(0, 0, Some("the server refused the listing"))],
            reported_minutes_ago: 10,
            later_reports_elsewhere: 0,
            expected_backlog: None,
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
            let transaction = begin(store, TransactionMode::Write).await.expect("age");
            let reported_at = transaction.now - TimeDelta::minutes(test_case.reported_minutes_ago);
            let (transaction, _) = query(
                transaction,
                "UPDATE recall_events SET occurred_at=$1 WHERE event_type='location_health' \
                 AND payload->'report'->>'target'='development'",
                vec![Parameter::Time(reported_at)],
            )
            .await
            .expect("aged reports");
            commit(transaction).await.expect("commit");
            for _ in 0..test_case.later_reports_elsewhere {
                report_location_health(
                    store,
                    location,
                    &LocationHealthReport {
                        event_id: Uuid::now_v7(),
                        session_id: Uuid::now_v7(),
                        target: "validation".into(),
                        health: LocationHealth::RecallDelivery {
                            missing: 0,
                            oldest_missing_at: None,
                            delivered: 1,
                            error: None,
                        },
                    },
                )
                .await
                .expect("report another target's pass");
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
                    .map(|backlog| (
                        backlog.missing,
                        backlog.failing_since.is_some(),
                        backlog.error.clone()
                    ))
                    .collect::<Vec<_>>(),
                test_case
                    .expected_backlog
                    .map(|(missing, failing, error)| (missing, failing, error.map(str::to_owned)))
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
