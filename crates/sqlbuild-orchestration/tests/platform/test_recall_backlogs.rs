//! A target's Recall delivery is a problem while runs have waited over an hour or no pass has succeeded for an hour, however many other reports arrive; a pass that copies everything clears it.

use chrono::{TimeDelta, Utc};
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::_helpers::health::observations::observe;
use crate::platform::_helpers::maintenance::watchdog::scan_health;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::models::{LocationFact, LocationHealth, LocationHealthReport};
use crate::platform::tests::helpers::deliver_all;
use crate::platform::tests::helpers::target_problems;
use crate::platform::tests::test_types::{RecallBacklogTestCase, RecallPruneTestCase};
use crate::platform::types::{PlatformEvent, PlatformEventEnvelope};
use crate::runs::models::RunLogRetention;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::health::models::ServerHealth;
use dagnet_server::problems::types::HostProblems;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_recall_delivery_reports_when_problems_are_read_then_only_a_backlog_older_than_an_hour_is_one()
 {
    let test_cases = [
        RecallBacklogTestCase {
            description: "SQLite: runs that waited two hours while the store refused writes",
            backend: Backend::Sqlite,
            reports: vec![(2, 120, 0, Some("the Recall store is read-only"))],
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), Some(0), Some("the Recall store is read-only"))),
        },
        RecallBacklogTestCase {
            description: "SQLite: a run that finished ten minutes ago waits its turn",
            backend: Backend::Sqlite,
            reports: vec![(3, 10, 0, None)],
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "SQLite: a run waiting two hours is listed even though the newest pass succeeded",
            backend: Backend::Sqlite,
            reports: vec![(2, 120, 0, None)],
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), None, None)),
        },
        RecallBacklogTestCase {
            description: "SQLite: a newer pass that copied everything clears an older backlog",
            backend: Backend::Sqlite,
            reports: vec![(4, 180, 5, Some("connection refused")), (0, 0, 0, None)],
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "SQLite: a newer pass that failed before counting keeps the counted backlog",
            backend: Backend::Sqlite,
            reports: vec![
                (2, 120, 5, Some("the Recall store is read-only")),
                (0, 0, 0, Some("the delivery pass timed out")),
            ],
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), Some(5), Some("the delivery pass timed out"))),
        },
        RecallBacklogTestCase {
            description: "SQLite: a target failing from its first pass for two hours stays listed after a thousand newer reports",
            backend: Backend::Sqlite,
            reports: vec![
                (0, 0, 130, Some("the server refused the listing")),
                (0, 0, 120, Some("the server refused the listing")),
            ],
            later_reports_elsewhere: 1001,
            expected_backlog: Some((None, Some(130), Some("the server refused the listing"))),
        },
        RecallBacklogTestCase {
            description: "SQLite: a target failing from its first pass ten minutes ago is not listed yet",
            backend: Backend::Sqlite,
            reports: vec![(0, 0, 10, Some("the server refused the listing"))],
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "SQLite: passes failing since a success two hours ago are listed from that success",
            backend: Backend::Sqlite,
            reports: vec![
                (0, 0, 150, Some("the server refused the listing")),
                (0, 0, 120, None),
                (0, 0, 90, Some("the server refused the listing")),
                (0, 0, 0, Some("the server refused the listing")),
            ],
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(0), Some(120), Some("the server refused the listing"))),
        },
        RecallBacklogTestCase {
            description: "SQLite: a success half an hour ago ends older failures, so a new failure is not listed yet",
            backend: Backend::Sqlite,
            reports: vec![
                (0, 0, 240, None),
                (0, 0, 180, Some("the server refused the listing")),
                (0, 0, 30, None),
                (0, 0, 0, Some("the server refused the listing")),
            ],
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: runs that waited two hours while the store refused writes",
            backend: Backend::Postgres,
            reports: vec![(2, 120, 0, Some("the Recall store is read-only"))],
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), Some(0), Some("the Recall store is read-only"))),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a run that finished ten minutes ago waits its turn",
            backend: Backend::Postgres,
            reports: vec![(3, 10, 0, None)],
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a run waiting two hours is listed even though the newest pass succeeded",
            backend: Backend::Postgres,
            reports: vec![(2, 120, 0, None)],
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), None, None)),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a newer pass that copied everything clears an older backlog",
            backend: Backend::Postgres,
            reports: vec![(4, 180, 5, Some("connection refused")), (0, 0, 0, None)],
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a newer pass that failed before counting keeps the counted backlog",
            backend: Backend::Postgres,
            reports: vec![
                (2, 120, 5, Some("the Recall store is read-only")),
                (0, 0, 0, Some("the delivery pass timed out")),
            ],
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(2), Some(5), Some("the delivery pass timed out"))),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a target failing from its first pass for two hours stays listed after a thousand newer reports",
            backend: Backend::Postgres,
            reports: vec![
                (0, 0, 130, Some("the server refused the listing")),
                (0, 0, 120, Some("the server refused the listing")),
            ],
            later_reports_elsewhere: 1001,
            expected_backlog: Some((None, Some(130), Some("the server refused the listing"))),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a target failing from its first pass ten minutes ago is not listed yet",
            backend: Backend::Postgres,
            reports: vec![(0, 0, 10, Some("the server refused the listing"))],
            later_reports_elsewhere: 0,
            expected_backlog: None,
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: passes failing since a success two hours ago are listed from that success",
            backend: Backend::Postgres,
            reports: vec![
                (0, 0, 150, Some("the server refused the listing")),
                (0, 0, 120, None),
                (0, 0, 90, Some("the server refused the listing")),
                (0, 0, 0, Some("the server refused the listing")),
            ],
            later_reports_elsewhere: 0,
            expected_backlog: Some((Some(0), Some(120), Some("the server refused the listing"))),
        },
        RecallBacklogTestCase {
            description: "PostgreSQL: a success half an hour ago ends older failures, so a new failure is not listed yet",
            backend: Backend::Postgres,
            reports: vec![
                (0, 0, 240, None),
                (0, 0, 180, Some("the server refused the listing")),
                (0, 0, 30, None),
                (0, 0, 0, Some("the server refused the listing")),
            ],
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
            for (missing, minutes, reported_minutes_ago, error) in &test_case.reports {
                report_location_health(
                    store,
                    location,
                    &LocationHealthReport {
                        event_id: Uuid::now_v7(),
                        session_id: Uuid::now_v7(),
                        target: "development".into(),
                        health: LocationHealth::RecallDelivery {
                            run_log_days: None,
                            since: None,
                            missing: *missing,
                            oldest_missing_at: (*missing > 0)
                                .then(|| Utc::now() - TimeDelta::minutes(*minutes)),
                            delivered: 0,
                            incomplete: 0,
                            error: error.map(str::to_owned),
                        },
                    },
                )
                .await
                .expect("report delivery pass");
                let transaction = begin(store, TransactionMode::Write).await.expect("age");
                let reported_at = transaction.now - TimeDelta::minutes(*reported_minutes_ago);
                let (transaction, _) = query(
                    transaction,
                    "UPDATE recall_events SET occurred_at=$1 WHERE storage_id=\
                     (SELECT MAX(storage_id) FROM recall_events WHERE event_type='location_health')",
                    vec![Parameter::Time(reported_at)],
                )
                .await
                .expect("aged report");
                commit(transaction).await.expect("commit");
            }
            for _ in 0..test_case.later_reports_elsewhere {
                report_location_health(
                    store,
                    location,
                    &LocationHealthReport {
                        event_id: Uuid::now_v7(),
                        session_id: Uuid::now_v7(),
                        target: "validation".into(),
                        health: LocationHealth::RecallDelivery {
                            run_log_days: None,
                            since: None,
                            missing: 0,
                            oldest_missing_at: None,
                            delivered: 1,
                            incomplete: 0,
                            error: None,
                        },
                    },
                )
                .await
                .expect("report another target's pass");
            }
            let transaction = begin(store, TransactionMode::Read).await.expect("read");
            let read_at = transaction.now;
            let (transaction, problems) = target_problems(
                transaction,
                (location, "development"),
                RunLogRetention::default(),
            )
            .await
            .expect("problems");
            commit(transaction).await.expect("commit");
            assert_eq!(
                problems
                    .recall_backlogs
                    .iter()
                    .map(|backlog| (
                        backlog.missing,
                        backlog
                            .failing_since
                            .map(|since| (read_at - since).num_minutes()),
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
            let (transaction, other) = target_problems(
                begin(store, TransactionMode::Read).await.expect("read"),
                (location, "validation"),
                RunLogRetention::default(),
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

#[test]
fn given_runs_waiting_for_the_recall_store_when_the_watchdog_scans_then_the_prune_warning_comes_at_halfway_and_reaches_sinks_once()
 {
    let day = 24 * 60;
    let test_cases = [
        RecallPruneTestCase {
            description: "SQLite: a run that ended half an hour ago is no problem yet",
            backend: Backend::Sqlite,
            reports: vec![(1, 30, false)],
            earlier_warnings: vec![],
            expected_fact: None,
            expected_events: 0,
        },
        RecallPruneTestCase {
            description: "SQLite: after an hour the backlog shows its prune date",
            backend: Backend::Sqlite,
            reports: vec![(1, 61, false)],
            earlier_warnings: vec![],
            expected_fact: Some(LocationFact::RecallBacklog),
            expected_events: 0,
        },
        RecallPruneTestCase {
            description: "SQLite: halfway to the prune date it warns once, however often replicas scan or the count changes",
            backend: Backend::Sqlite,
            reports: vec![(3, 8 * day, false), (5, 8 * day, false)],
            earlier_warnings: vec![],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 1,
        },
        RecallPruneTestCase {
            description: "SQLite: a recovery that copies the oldest runs a pass at a time warns once",
            backend: Backend::Sqlite,
            reports: vec![(3, 9 * day, false), (2, 8 * day, false)],
            earlier_warnings: vec![],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 1,
        },
        RecallPruneTestCase {
            description: "SQLite: passes that fail for days warn once, though pruning makes a newer run the oldest",
            backend: Backend::Sqlite,
            reports: vec![
                (3, 9 * day, true),
                (2, 8 * day, true),
                (2, 8 * day - 60, true),
            ],
            earlier_warnings: vec![],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 1,
        },
        RecallPruneTestCase {
            description: "SQLite: a warning from an earlier outage, before these runs ended, holds back no new one",
            backend: Backend::Sqlite,
            reports: vec![(2, 8 * day, true)],
            earlier_warnings: vec![9 * day],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 2,
        },
        RecallPruneTestCase {
            description: "SQLite: a warning within a pass's reply time of the oldest run ending holds back no new one",
            backend: Backend::Sqlite,
            reports: vec![(2, 8 * day, true)],
            earlier_warnings: vec![8 * day - 4],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 2,
        },
        RecallPruneTestCase {
            description: "SQLite: a warning recorded after the oldest waiting run ended holds back another",
            backend: Backend::Sqlite,
            reports: vec![(2, 8 * day, true)],
            earlier_warnings: vec![8 * day - 6],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 1,
        },
        RecallPruneTestCase {
            description: "PostgreSQL: a run that ended half an hour ago is no problem yet",
            backend: Backend::Postgres,
            reports: vec![(1, 30, false)],
            earlier_warnings: vec![],
            expected_fact: None,
            expected_events: 0,
        },
        RecallPruneTestCase {
            description: "PostgreSQL: after an hour the backlog shows its prune date",
            backend: Backend::Postgres,
            reports: vec![(1, 61, false)],
            earlier_warnings: vec![],
            expected_fact: Some(LocationFact::RecallBacklog),
            expected_events: 0,
        },
        RecallPruneTestCase {
            description: "PostgreSQL: halfway to the prune date it warns once, however often replicas scan or the count changes",
            backend: Backend::Postgres,
            reports: vec![(3, 8 * day, false), (5, 8 * day, false)],
            earlier_warnings: vec![],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 1,
        },
        RecallPruneTestCase {
            description: "PostgreSQL: a recovery that copies the oldest runs a pass at a time warns once",
            backend: Backend::Postgres,
            reports: vec![(3, 9 * day, false), (2, 8 * day, false)],
            earlier_warnings: vec![],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 1,
        },
        RecallPruneTestCase {
            description: "PostgreSQL: passes that fail for days warn once, though pruning makes a newer run the oldest",
            backend: Backend::Postgres,
            reports: vec![
                (3, 9 * day, true),
                (2, 8 * day, true),
                (2, 8 * day - 60, true),
            ],
            earlier_warnings: vec![],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 1,
        },
        RecallPruneTestCase {
            description: "PostgreSQL: a warning from an earlier outage, before these runs ended, holds back no new one",
            backend: Backend::Postgres,
            reports: vec![(2, 8 * day, true)],
            earlier_warnings: vec![9 * day],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 2,
        },
        RecallPruneTestCase {
            description: "PostgreSQL: a warning within a pass's reply time of the oldest run ending holds back no new one",
            backend: Backend::Postgres,
            reports: vec![(2, 8 * day, true)],
            earlier_warnings: vec![8 * day - 4],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 2,
        },
        RecallPruneTestCase {
            description: "PostgreSQL: a warning recorded after the oldest waiting run ended holds back another",
            backend: Backend::Postgres,
            reports: vec![(2, 8 * day, true)],
            earlier_warnings: vec![8 * day - 6],
            expected_fact: Some(LocationFact::RecallPruneSoon),
            expected_events: 1,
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
            let retention = RunLogRetention::default();
            let (_running, idle) = tokio::sync::watch::channel(false);
            let started = Utc::now();
            let mut oldest = started;
            for minutes in &test_case.earlier_warnings {
                let mut transaction = begin(store, TransactionMode::Write).await.expect("write");
                transaction.now = started - TimeDelta::minutes(*minutes);
                let warned_at = transaction.now;
                let earlier = PlatformEvent::RecallPruneSoon {
                    location_id: location,
                    target: "development".into(),
                    missing: Some(1),
                    oldest_missing_at: warned_at - TimeDelta::days(8),
                    prunes_at: warned_at + TimeDelta::days(6),
                };
                commit(
                    observe(transaction, Uuid::now_v7(), (earlier, None))
                        .await
                        .expect("earlier warning"),
                )
                .await
                .expect("commit");
            }
            for (missing, minutes, failed) in &test_case.reports {
                oldest = started - TimeDelta::minutes(*minutes);
                report_location_health(
                    store,
                    location,
                    &LocationHealthReport {
                        event_id: Uuid::now_v7(),
                        session_id: Uuid::now_v7(),
                        target: "development".into(),
                        health: LocationHealth::RecallDelivery {
                            run_log_days: None,
                            since: None,
                            missing: *missing,
                            oldest_missing_at: (*missing > 0).then_some(oldest),
                            delivered: 0,
                            incomplete: 0,
                            error: failed.then(|| "connection refused".to_owned()),
                        },
                    },
                )
                .await
                .expect("report delivery pass");
                for _ in 0..2 {
                    scan_health(store, (&ServerHealth::new("test", false), retention), &idle)
                        .await
                        .expect("watchdog scan");
                }
            }
            let (transaction, problems) = target_problems(
                begin(store, TransactionMode::Read).await.expect("read"),
                (location, "development"),
                retention,
            )
            .await
            .expect("problems");
            commit(transaction).await.expect("commit");
            let recall_facts: Vec<LocationFact> = problems
                .facts()
                .into_iter()
                .filter(|fact| {
                    matches!(
                        fact,
                        LocationFact::RecallBacklog | LocationFact::RecallPruneSoon
                    )
                })
                .collect();
            assert_eq!(
                recall_facts,
                test_case.expected_fact.into_iter().collect::<Vec<_>>(),
                "{}",
                test_case.description
            );
            assert_eq!(
                problems
                    .recall_backlogs
                    .iter()
                    .map(|backlog| backlog.prunes_at.map(|at| (at - oldest).num_days()))
                    .collect::<Vec<_>>(),
                test_case
                    .expected_fact
                    .map(|_| Some(i64::from(retention.days())))
                    .into_iter()
                    .collect::<Vec<_>>(),
                "{}: the backlog names the date the oldest waiting run's log goes",
                test_case.description
            );
            let warnings = |events: &[PlatformEventEnvelope]| {
                events
                    .iter()
                    .filter(|event| {
                        matches!(
                            event.payload.platform,
                            PlatformEvent::RecallPruneSoon { .. }
                        )
                    })
                    .count()
            };
            let delivered = deliver_all(store).await;
            assert_eq!(
                warnings(&delivered),
                test_case.expected_events,
                "{}: the warning reaches a platform sink once per outage",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
