//! People queue plans on one target and wait their turn, one location's plan slots share the queue without taking a plan another holds, and its work loop leaves plans to them.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::api::tests::helpers::turns;
use crate::api::tests::plans_helpers::{queue_plans, register_instance};
use crate::api::tests::test_types::{
    HeldPlanTestCase, PlanQueuePositionTestCase, ScopedPollTestCase,
};
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::person_reads::read_person_plan_summary::read_person_plan_summary;
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::main::work::request_location_work::request_location_work;
use crate::platform::models::{LocationWork, LocationWorkRequest};
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::platform::constants::HELD_PLAN_LIMIT;
use dagnet_server::platform::models::{LocationWorkPoll, LocationWorkScope};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::TransactionMode;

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
            let (poll, check_in) = turns(register_instance(store, location)).await;
            let (empty, poll_turns) = turns(claim_location_work(store, location, &poll)).await;
            assert!(
                empty.expect("idle poll").is_none()
                    && poll_turns
                        .iter()
                        .all(|(mode, _)| *mode == TransactionMode::Read)
                    && (matches!(test_case.backend, Backend::Sqlite) || check_in.is_empty()),
                "{}: idle polls only read and PostgreSQL check-ins never take the writer",
                test_case.description
            );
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

#[test]
fn given_a_plan_and_a_connection_check_waiting_when_the_work_loop_and_a_plan_slot_poll_then_each_takes_only_its_own_kind()
 {
    const LOOP_SLOT_SLOT_LOOP: &[Option<&str>] = &[None, Some("plan"), None, Some("check")];
    let test_cases = [
        ScopedPollTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_claims: LOOP_SLOT_SLOT_LOOP,
        },
        ScopedPollTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_claims: LOOP_SLOT_SLOT_LOOP,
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
            let work_loop = LocationWorkPoll {
                scope: LocationWorkScope::Work,
                ..poll.clone()
            };
            let (_, plan) = queue_plans(store, (&context, admin), location, 1).await[0];
            let check = LocationWorkRequest {
                request_id: Uuid::now_v7(),
                location_id: location,
                target: poll.target.clone(),
                reason: "Check orders connectivity".into(),
                work: LocationWork::CheckConnection {},
            };
            let kinds = BTreeMap::from([(plan, "plan"), (check.request_id, "check")]);
            let claim = async |slot: &LocationWorkPoll| {
                claim_location_work(store, location, slot)
                    .await
                    .expect("claim")
                    .map(|claim| kinds[&claim.request.request_id])
            };
            let mut claims: Vec<Option<&str>> = vec![claim(&work_loop).await];
            let slot = LocationWorkPoll {
                scope: LocationWorkScope::Plans,
                ..poll.clone()
            };
            claims.push(claim(&slot).await);
            request_location_work(store, (&context, None), &check)
                .await
                .expect("queue the check");
            let holding = LocationWorkPoll {
                held: vec![plan],
                ..slot.clone()
            };
            claims.push(claim(&holding).await);
            claims.push(claim(&work_loop).await);
            assert_eq!(
                claims,
                test_case.expected_claims.to_vec(),
                "{}: the work loop never takes a plan, a plan slot takes a plan though plans go last, and never other work",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
