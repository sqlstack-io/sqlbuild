//! A checking-in location whose latest load failed is a problem people see and a platform event alerts receive, once, however many Recall delivery passes it reported since; the watchdog records them a page per writer turn.

use uuid::Uuid;

use crate::api::tests::helpers::{turns, widest_writer_turn};
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::_helpers::location::liveness::observe_failing_locations;
use crate::platform::constants::RECENT_HEALTH_LIMIT;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::person_reads::read_person_problems::read_person_problems;
use crate::platform::models::{LocationHealth, LocationHealthReport, LocationState};
use crate::platform::tests::failing_locations_helpers::{
    failing_events, failing_locations, installation,
};
use crate::platform::tests::test_types::{FailingLocationPagesTestCase, FailingLocationTestCase};
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_a_location_whose_latest_load_failed_when_problems_are_read_then_it_is_a_problem_and_one_event()
 {
    let test_cases = [
        FailingLocationTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_error: "job loaders_job: path selectors require an explicit root",
        },
        FailingLocationTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_error: "job loaders_job: path selectors require an explicit root",
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("administrator");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let session_id = Uuid::now_v7();
            let delivery_passes = std::iter::repeat_with(|| LocationHealth::RecallDelivery {
                run_log_days: None,
                since: None,
                missing: 0,
                oldest_missing_at: None,
                delivered: 1,
                incomplete: 0,
                error: None,
            })
            .take(RECENT_HEALTH_LIMIT);
            for health in [
                LocationHealth::Heartbeat {},
                LocationHealth::CompileFailed {
                    generation: 2,
                    rules: None,
                    error: Some(test_case.expected_error.to_owned()),
                    git_revision: None,
                    image_id: None,
                },
            ]
            .into_iter()
            .chain(delivery_passes)
            {
                report_location_health(
                    store,
                    location,
                    &LocationHealthReport {
                        event_id: Uuid::now_v7(),
                        session_id,
                        target: "development".into(),
                        health,
                    },
                )
                .await
                .expect("report");
            }
            let problems = read_person_problems(
                store,
                admin,
                (
                    DefaultRole::None,
                    crate::runs::models::RunLogRetention::default(),
                ),
            )
            .await
            .expect("problems");
            let failing: Vec<(LocationState, Option<String>, Option<i64>)> = problems
                .failing_locations
                .iter()
                .map(|failing| {
                    (
                        failing.state,
                        failing.error.clone(),
                        failing.serving.as_ref().map(|snapshot| snapshot.generation),
                    )
                })
                .collect();
            assert_eq!(
                failing,
                [(
                    LocationState::FallingBack,
                    Some(test_case.expected_error.to_owned()),
                    Some(published.generation)
                )],
                "{}: the failure, its error and the generation served instead",
                test_case.description
            );
            let installation = {
                let transaction = begin(store, TransactionMode::Read).await.expect("begin");
                let (transaction, rows) = query(
                    transaction,
                    "SELECT installation_id FROM sqb_installation",
                    Vec::new(),
                )
                .await
                .expect("installation");
                commit(transaction).await.expect("commit");
                rows[0]["installation_id"]
                    .as_str()
                    .and_then(|id| id.parse::<Uuid>().ok())
                    .expect("an installation")
            };
            observe_failing_locations(store, installation)
                .await
                .expect("scan");
            observe_failing_locations(store, installation)
                .await
                .expect("scan again");
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, events) = query(
                transaction,
                "SELECT payload FROM recall_events WHERE event_type=$1",
                vec![Parameter::Text("platform_location_failing".into())],
            )
            .await
            .expect("events");
            commit(transaction).await.expect("commit");
            let states: Vec<&str> = events
                .iter()
                .filter_map(|row| row["payload"]["platform"]["state"].as_str())
                .collect();
            assert_eq!(
                states,
                ["falling_back"],
                "{}: one platform event per failure, however often the watchdog scans",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_many_failing_locations_when_the_watchdog_records_them_then_its_widest_writer_turn_is_the_same_as_for_a_few()
 {
    let test_cases = [
        FailingLocationPagesTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            failing: [10, 100],
            expected_events: [10, 100],
        },
        FailingLocationPagesTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            failing: [10, 100],
            expected_events: [10, 100],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let installation = installation(store).await;
            let mut widest: Vec<usize> = Vec::new();
            let mut events: Vec<usize> = Vec::new();
            let mut published = 0;
            for failing in test_case.failing {
                failing_locations(store, (published, failing - published)).await;
                published = failing;
                let (scan, recorded) = turns(observe_failing_locations(store, installation)).await;
                scan.expect("scan");
                widest.push(widest_writer_turn(&recorded));
                events.push(failing_events(store).await);
            }
            assert_eq!(
                events, test_case.expected_events,
                "{}: one event for each failing location",
                test_case.description
            );
            assert_eq!(
                widest[0], widest[1],
                "{}: the widest writer turn at {} and at {} failing locations",
                test_case.description, test_case.failing[0], test_case.failing[1]
            );
            close_test_store(fixture).await;
        });
    }
}
