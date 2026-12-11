//! People queue plans on one target and wait their turn, and one location's plan slots share the queue without taking a plan another holds.

use uuid::Uuid;

use crate::api::tests::plans_helpers::{queue_plans, register_instance};
use crate::api::tests::test_types::{HeldPlanTestCase, PlanQueuePositionTestCase};
use crate::authorization::main::people::bootstrap_user::bootstrap_user;
use crate::credentials::models::AuditContext;
use crate::credentials::tests::location_helpers::create_location;
use crate::platform::constants::HELD_PLAN_LIMIT;
use crate::platform::main::person_reads::read_person_plan_summary::read_person_plan_summary;
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::models::{LocationWorkPoll, LocationWorkScope};
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::errors::ControlError;
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_more_plans_than_a_location_runs_when_each_requester_reads_theirs_then_it_waits_in_the_queue_behind_the_plans_asked_before_it()
 {
    const UNCLAIMED: Option<&str> = Some("Waiting for the location to take it");
    let test_cases = [
        PlanQueuePositionTestCase {
            description: "SQLite, five people plan one target",
            backend: Backend::Sqlite,
            queued: 5,
            expected_waiting: &[
                UNCLAIMED,
                Some("Waiting for 1 plan ahead of yours"),
                Some("Waiting for 2 plans ahead of yours"),
                Some("Waiting for 3 plans ahead of yours"),
                Some("Waiting for 4 plans ahead of yours"),
            ],
            expected_after_claim: &[
                None,
                UNCLAIMED,
                Some("Waiting for 1 plan ahead of yours"),
                Some("Waiting for 2 plans ahead of yours"),
                Some("Waiting for 3 plans ahead of yours"),
            ],
        },
        PlanQueuePositionTestCase {
            description: "PostgreSQL, two people plan one target",
            backend: Backend::Postgres,
            queued: 2,
            expected_waiting: &[UNCLAIMED, Some("Waiting for 1 plan ahead of yours")],
            expected_after_claim: &[None, UNCLAIMED],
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
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let poll = register_instance(store, location).await;
            let queued = queue_plans(store, (&context, admin), location, test_case.queued).await;
            let steps = || async {
                let mut steps = Vec::new();
                for (person, request_id) in &queued {
                    let read = read_person_plan_summary(
                        store,
                        (&context, *person),
                        (location, "development", *request_id),
                    )
                    .await
                    .expect("read")
                    .expect("plan");
                    steps.push(read.progress.and_then(|progress| progress.step));
                }
                steps
            };
            let waiting = steps().await;
            claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("the oldest plan");
            let after_claim = steps().await;
            let expected = |steps: &[Option<&str>]| -> Vec<Option<String>> {
                steps.iter().map(|step| step.map(str::to_owned)).collect()
            };
            assert_eq!(
                (waiting, after_claim),
                (
                    expected(test_case.expected_waiting),
                    expected(test_case.expected_after_claim)
                ),
                "{}: each waiting plan names the plans asked before it that no location has taken, and moves up once the oldest is taken",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_plans_one_location_holds_when_its_next_slot_polls_then_it_claims_the_oldest_plan_nobody_holds()
 {
    let test_cases = [
        HeldPlanTestCase {
            description: "SQLite, three slots share three plans and a fourth finds none",
            backend: Backend::Sqlite,
            queued: 3,
            expected_claims: &[Some(0), Some(1), Some(2), None],
        },
        HeldPlanTestCase {
            description: "PostgreSQL, two slots share two plans and a third finds none",
            backend: Backend::Postgres,
            queued: 2,
            expected_claims: &[Some(0), Some(1), None],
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
                .expect("bootstrap");
            let location = create_location(store, "orders", "test-owner")
                .await
                .expect("location");
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let poll = register_instance(store, location).await;
            let queued: Vec<Uuid> =
                queue_plans(store, (&context, admin), location, test_case.queued)
                    .await
                    .into_iter()
                    .map(|(_, request_id)| request_id)
                    .collect();
            let mut held: Vec<Uuid> = Vec::new();
            let mut claims: Vec<Option<usize>> = Vec::new();
            for _ in test_case.expected_claims {
                let slot = LocationWorkPoll {
                    scope: LocationWorkScope::Plans,
                    held: held.clone(),
                    ..poll.clone()
                };
                let claimed: Option<Uuid> = claim_location_work(store, location, &slot)
                    .await
                    .expect("claim")
                    .map(|claim| claim.request.request_id);
                held.extend(claimed);
                claims.push(
                    claimed.and_then(|request_id| {
                        queued.iter().position(|queued| *queued == request_id)
                    }),
                );
            }
            let too_many = LocationWorkPoll {
                held: (0..=HELD_PLAN_LIMIT).map(|_| Uuid::now_v7()).collect(),
                ..poll.clone()
            };
            let refused: bool = matches!(
                claim_location_work(store, location, &too_many).await,
                Err(ControlError::Invalid(_))
            );
            assert_eq!(
                (claims, refused),
                (test_case.expected_claims.to_vec(), true),
                "{}: a slot never takes back a plan another slot of its session holds, and a poll naming more plans than a location runs is refused",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
