//! A location poll with nothing due answers from a read, even while another writer holds the writer; work to claim, stalled work or a plan no one waits for takes the writer, which checks again, so two instances never claim the same work.

use std::time::Duration;

use futures_util::future::OptionFuture;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::tests::helpers::begun;
use crate::api::tests::plans_helpers::{
    check_with_expired_lease, expired_check, held_plan, nothing_waits, other_instances_plan,
    owner_context, plan_state, poll_setup, register_instance, waiting_plan,
};
use crate::api::tests::test_types::{CompetingPollTestCase, ReadFirstPollTestCase};
use crate::authorization::main::people::bootstrap_user::bootstrap_user;
use crate::credentials::tests::location_helpers::create_location;
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::main::work::request_location_work::request_location_work;
use crate::platform::models::{LocationWork, LocationWorkPoll, LocationWorkRequest};
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, migrate_store::migrate_store};
use crate::store::models::TransactionMode;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

const READ: &[TransactionMode] = &[TransactionMode::Read];
const READ_THEN_WRITE: &[TransactionMode] = &[TransactionMode::Read, TransactionMode::Write];

#[test]
fn given_a_location_target_when_one_of_its_instances_polls_then_it_takes_the_writer_only_when_work_or_cleanup_is_due()
 {
    let test_cases = [
        ReadFirstPollTestCase {
            description: "SQLite, nothing waits",
            backend: Backend::Sqlite,
            setup: nothing_waits(),
            writer_held: true,
            expected_claim: None,
            expected_plan_code: None,
            expected_transactions: READ,
        },
        ReadFirstPollTestCase {
            description: "PostgreSQL, nothing waits",
            backend: Backend::Postgres,
            setup: nothing_waits(),
            writer_held: true,
            expected_claim: None,
            expected_plan_code: None,
            expected_transactions: READ,
        },
        ReadFirstPollTestCase {
            description: "PostgreSQL, a plan slot holding the only plan",
            backend: Backend::Postgres,
            setup: held_plan(),
            writer_held: true,
            expected_claim: None,
            expected_plan_code: None,
            expected_transactions: READ,
        },
        ReadFirstPollTestCase {
            description: "SQLite, a check whose deadline passed",
            backend: Backend::Sqlite,
            setup: expired_check(),
            writer_held: true,
            expected_claim: None,
            expected_plan_code: None,
            expected_transactions: READ,
        },
        ReadFirstPollTestCase {
            description: "SQLite, a plan the other instance runs, seen 80 seconds ago",
            backend: Backend::Sqlite,
            setup: other_instances_plan(80),
            writer_held: true,
            expected_claim: None,
            expected_plan_code: None,
            expected_transactions: READ,
        },
        ReadFirstPollTestCase {
            description: "PostgreSQL, a waiting plan read 80 seconds ago",
            backend: Backend::Postgres,
            setup: waiting_plan(80, None),
            writer_held: true,
            expected_claim: None,
            expected_plan_code: None,
            expected_transactions: READ,
        },
        ReadFirstPollTestCase {
            description: "SQLite, a waiting plan whose requester left 20 seconds ago",
            backend: Backend::Sqlite,
            setup: waiting_plan(21, Some(20)),
            writer_held: true,
            expected_claim: None,
            expected_plan_code: None,
            expected_transactions: READ,
        },
        ReadFirstPollTestCase {
            description: "SQLite, a waiting plan read 100 seconds ago",
            backend: Backend::Sqlite,
            setup: waiting_plan(100, None),
            writer_held: false,
            expected_claim: None,
            expected_plan_code: Some("plan_cancelled"),
            expected_transactions: READ_THEN_WRITE,
        },
        ReadFirstPollTestCase {
            description: "PostgreSQL, a waiting plan whose requester left 40 seconds ago",
            backend: Backend::Postgres,
            setup: waiting_plan(41, Some(40)),
            writer_held: false,
            expected_claim: None,
            expected_plan_code: Some("plan_cancelled"),
            expected_transactions: READ_THEN_WRITE,
        },
        ReadFirstPollTestCase {
            description: "PostgreSQL, a plan the other instance runs, seen 100 seconds ago",
            backend: Backend::Postgres,
            setup: other_instances_plan(100),
            writer_held: false,
            expected_claim: None,
            expected_plan_code: Some("location_silent"),
            expected_transactions: READ_THEN_WRITE,
        },
        ReadFirstPollTestCase {
            description: "SQLite, a plan the other instance runs, seen 100 seconds ago",
            backend: Backend::Sqlite,
            setup: other_instances_plan(100),
            writer_held: false,
            expected_claim: None,
            expected_plan_code: Some("location_silent"),
            expected_transactions: READ_THEN_WRITE,
        },
        ReadFirstPollTestCase {
            description: "PostgreSQL, a check whose lease the other instance let lapse",
            backend: Backend::Postgres,
            setup: check_with_expired_lease(),
            writer_held: false,
            expected_claim: Some("check"),
            expected_plan_code: None,
            expected_transactions: READ_THEN_WRITE,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = owner_context();
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let (poll, kinds) =
                poll_setup(store, (&context, admin), location, &test_case.setup).await;
            let held = OptionFuture::from(
                test_case
                    .writer_held
                    .then(|| begin(store, TransactionMode::Write)),
            )
            .await
            .map(|held| held.expect("hold the writer"));
            let (claimed, transactions) = begun(tokio::time::timeout(
                Duration::from_secs(5),
                claim_location_work(store, location, &poll),
            ))
            .await;
            let released: Option<()> = OptionFuture::from(held.map(commit))
                .await
                .map(|released| released.expect("let the writer go"));
            let claimed = claimed
                .map(|claimed| {
                    claimed
                        .expect("claim")
                        .map(|claim| kinds[&claim.request.request_id])
                })
                .map_err(|_| "no answer while another writer held the writer");
            let plan_code = OptionFuture::from(
                kinds
                    .iter()
                    .find(|(_, kind)| **kind == "plan")
                    .map(|(request_id, _)| plan_state(store, *request_id)),
            )
            .await
            .map_or(Value::Null, |(code, _)| code);
            assert_eq!(
                (claimed, plan_code, transactions, released.is_some()),
                (
                    Ok(test_case.expected_claim),
                    json!(test_case.expected_plan_code),
                    test_case.expected_transactions.to_vec(),
                    test_case.writer_held,
                ),
                "{}: a poll with nothing due answers from a read without waiting for the writer, and one with work or cleanup due takes the writer and does it",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_one_connection_check_when_two_instances_of_a_location_poll_at_once_then_one_claims_it_and_an_instance_that_never_checked_in_is_refused()
 {
    let test_cases = [
        CompetingPollTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_claims: 1,
            expected_refused: true,
        },
        CompetingPollTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_claims: 1,
            expected_refused: true,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = owner_context();
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let (first, second) = (
                register_instance(store, location).await,
                register_instance(store, location).await,
            );
            let check = LocationWorkRequest {
                request_id: Uuid::now_v7(),
                location_id: location,
                target: first.target.clone(),
                reason: "Check orders connectivity".into(),
                work: LocationWork::CheckConnection {},
            };
            request_location_work(store, (&context, None), &check)
                .await
                .expect("queue the check");
            let (one, other) = futures_util::future::join(
                claim_location_work(store, location, &first),
                claim_location_work(store, location, &second),
            )
            .await;
            let claims = [one, other]
                .into_iter()
                .map(|claimed| claimed.expect("claim"))
                .filter(Option::is_some)
                .count();
            let stranger = LocationWorkPoll {
                session_id: Uuid::now_v7(),
                ..first.clone()
            };
            let refused = matches!(
                claim_location_work(store, location, &stranger).await,
                Err(ControlError::UnregisteredInstance(_))
            );
            assert_eq!(
                (claims, refused),
                (test_case.expected_claims, test_case.expected_refused),
                "{}: however the two polls interleave, the writer's own check lets only one take the check; an instance that never checked in is refused",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
