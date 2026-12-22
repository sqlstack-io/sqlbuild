//! A target's last full sync outlasts the window of recent health reports, and only a clean, completed sync moves it.

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::api::tests::helpers::check_in;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::health::read_person_location_health::read_person_location_health;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::person_reads::read_person_problems::read_person_problems;
use crate::platform::models::{
    LocationHealth, LocationHealthReport, WarehouseReadFailure, WarehouseSyncFailure,
};
use crate::platform::tests::helpers::sync_report;
use crate::platform::tests::test_types::SyncCompletionTestCase;
use crate::runs::models::RunLogRetention;
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::models::ServerPoolCaps;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

/// What a target's last full sync must survive, each named by what it checks.
const EXPECTED_OUTCOMES: &[(&str, bool)] = &[
    ("a first sync still running has no completion", true),
    ("a completed sync that delivered no rows still counts", true),
    (
        "another target of the location stays without a completion",
        true,
    ),
    ("the completion is now a month old", true),
    ("the replayed report is a duplicate", true),
    (
        "a replay, a failed, partial or halted sync and a running one keep the last completion",
        true,
    ),
    (
        "once failures fill the window, the sync and its failure still name the last completion",
        true,
    ),
    (
        "an upgraded store has no completion until the next one",
        true,
    ),
    ("the next completed sync after an upgrade is recorded", true),
    (
        "another target of the location still has no completion",
        true,
    ),
];

#[test]
fn given_a_completed_sync_when_later_reports_fail_replay_or_fill_the_window_then_its_time_stays_per_target()
 {
    let test_cases = [
        SyncCompletionTestCase {
            description: "SQLite store",
            expected_outcomes: EXPECTED_OUTCOMES,
            backend: Backend::Sqlite,
        },
        SyncCompletionTestCase {
            description: "PostgreSQL store",
            expected_outcomes: EXPECTED_OUTCOMES,
            backend: Backend::Postgres,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let mut outcomes: Vec<(&str, bool)> = Vec::new();
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("admin");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            for target in ["development", "production"] {
                check_in(store, location, target).await;
            }
            let caps = ServerPoolCaps::default();
            let read = |target: &'static str| {
                read_person_location_health(
                    store,
                    (&context, admin),
                    (location, target),
                    (DefaultRole::None, &caps, RunLogRetention::default()),
                )
            };
            let completed_at = |target: &'static str| async move {
                read(target)
                    .await
                    .expect("health")
                    .warehouse_sync
                    .completed_at
            };
            let page = |failure: Option<WarehouseSyncFailure>,
                        (read_failure, halted, completed): (
                Option<WarehouseReadFailure>,
                bool,
                bool,
            )| LocationHealthReport {
                target: "development".into(),
                ..sync_report(0, failure, (read_failure, halted, completed)).report
            };
            let send = |report: LocationHealthReport| async move {
                report_location_health(store, location, &report)
                    .await
                    .expect("report")
            };

            send(page(None, (None, false, false))).await;
            outcomes.push((
                "a first sync still running has no completion",
                completed_at("development").await.is_none(),
            ));

            let completed = page(None, (None, false, true));
            send(completed.clone()).await;
            let first: Option<DateTime<Utc>> = completed_at("development").await;
            outcomes.push((
                "a completed sync that delivered no rows still counts",
                first.is_some(),
            ));
            outcomes.push((
                "another target of the location stays without a completion",
                completed_at("production").await.is_none(),
            ));

            let transaction = begin(store, TransactionMode::Write).await.expect("age");
            let aged = transaction.now - TimeDelta::days(30);
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_warehouse_sync_completions SET completed_at=$1",
                vec![Parameter::Time(aged)],
            )
            .await
            .expect("aged completion");
            commit(transaction).await.expect("aged");
            let kept: Option<DateTime<Utc>> = completed_at("development").await;
            outcomes.push(("the completion is now a month old", kept < first));
            outcomes.push(("the replayed report is a duplicate", !send(completed).await));
            for (failure, partial) in [
                (Some(WarehouseSyncFailure::Read), (None, false, true)),
                (
                    None,
                    (Some(WarehouseReadFailure::ReadError {}), false, true),
                ),
                (Some(WarehouseSyncFailure::Read), (None, true, true)),
                (None, (None, false, false)),
            ] {
                send(page(failure, partial)).await;
            }
            outcomes.push((
                "a replay, a failed, partial or halted sync and a running one keep the last completion",
                completed_at("development").await == kept,
            ));

            for _ in 0..101 {
                send(page(
                    Some(WarehouseSyncFailure::Read),
                    (Some(WarehouseReadFailure::ReadError {}), false, false),
                ))
                .await;
            }
            let health = read("development")
                .await
                .expect("health after 101 failures");
            let window_success = health.observations.iter().any(|observation| {
                matches!(
                    observation.report.health,
                    LocationHealth::WarehouseSync { failure: None, .. }
                )
            });
            let problems = read_person_problems(
                store,
                admin,
                (DefaultRole::None, RunLogRetention::default()),
            )
            .await
            .expect("problems");
            outcomes.push((
                "once failures fill the window, the sync and its failure still name the last completion",
                (
                    window_success,
                    health.warehouse_sync.completed_at,
                    problems
                        .failing_syncs
                        .iter()
                        .map(|sync| (sync.target.as_str(), sync.last_success_at))
                        .collect::<Vec<_>>(),
                ) == (false, kept, vec![("development", kept)]),
            ));

            let transaction = begin(store, TransactionMode::Write).await.expect("upgrade");
            let (transaction, _) = query(
                transaction,
                "DELETE FROM sqb_warehouse_sync_completions",
                vec![],
            )
            .await
            .expect("store from before completions");
            commit(transaction).await.expect("upgraded");
            outcomes.push((
                "an upgraded store has no completion until the next one",
                completed_at("development").await.is_none(),
            ));
            send(page(None, (None, false, true))).await;
            outcomes.push((
                "the next completed sync after an upgrade is recorded",
                completed_at("development").await > kept,
            ));
            outcomes.push((
                "another target of the location still has no completion",
                completed_at("production").await.is_none(),
            ));
            assert_eq!(
                outcomes, test_case.expected_outcomes,
                "{}: each outcome names what it checks",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
