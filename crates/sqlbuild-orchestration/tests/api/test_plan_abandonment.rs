//! A plan no one waits for, or whose requester cancels it, ends cancelled before the location plans it, or fences it.

use chrono::{TimeDelta, Utc};
use futures_util::future::OptionFuture;
use serde_json::json;
use uuid::Uuid;

use crate::api::tests::helpers::begun;
use crate::api::tests::plans_helpers::{
    claim_when, expected_state, late_reports_fenced, owner_context, person, plan_request,
    plan_state, queue_plans, register_instance,
};
use crate::api::tests::test_types::{PlanAbandonTestCase, PlanCancelTestCase};
use crate::authorization::main::people::bootstrap_user::bootstrap_user;
use crate::authorization::models::BuiltinRole;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::constants::PLAN_QUEUE_LIMIT;
use crate::platform::main::person_reads::read_person_plan_summary::read_person_plan_summary;
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::models::LocationWorkProgress;
use crate::runs::main::requests::cancel_person_plan::cancel_person_plan;
use crate::runs::main::requests::leave_person_plan::leave_person_plan;
use crate::runs::main::requests::request_person_plan::request_person_plan;
use crate::runs::models::PlanRequest;
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::scheduler::tests::contracts::helpers::execute_with;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_an_unfinished_plan_when_its_requester_stops_waiting_then_the_server_cancels_it() {
    let test_cases = [
        PlanAbandonTestCase {
            description: "SQLite, a waiting plan unread for 100 seconds",
            backend: Backend::Sqlite,
            claimed: false,
            read_seconds_ago: Some(100),
            left_seconds_ago: None,
            read_again: false,
            expected_cancelled: true,
        },
        PlanAbandonTestCase {
            description: "PostgreSQL, a waiting plan unread for 80 seconds, as a background tab reads it",
            backend: Backend::Postgres,
            claimed: false,
            read_seconds_ago: Some(80),
            left_seconds_ago: None,
            read_again: false,
            expected_cancelled: false,
        },
        PlanAbandonTestCase {
            description: "PostgreSQL, a plan never read, asked for 100 seconds ago, as plans stored before reads were recorded",
            backend: Backend::Postgres,
            claimed: false,
            read_seconds_ago: None,
            left_seconds_ago: None,
            read_again: false,
            expected_cancelled: true,
        },
        PlanAbandonTestCase {
            description: "SQLite, a waiting plan whose requester left its page 40 seconds ago",
            backend: Backend::Sqlite,
            claimed: false,
            read_seconds_ago: Some(41),
            left_seconds_ago: Some(40),
            read_again: false,
            expected_cancelled: true,
        },
        PlanAbandonTestCase {
            description: "PostgreSQL, a waiting plan whose requester left its page 20 seconds ago",
            backend: Backend::Postgres,
            claimed: false,
            read_seconds_ago: Some(21),
            left_seconds_ago: Some(20),
            read_again: false,
            expected_cancelled: false,
        },
        PlanAbandonTestCase {
            description: "SQLite, a waiting plan left 40 seconds ago and read since, as from another tab",
            backend: Backend::Sqlite,
            claimed: false,
            read_seconds_ago: Some(41),
            left_seconds_ago: Some(40),
            read_again: true,
            expected_cancelled: false,
        },
        PlanAbandonTestCase {
            description: "PostgreSQL, a plan the location runs, unread for 100 seconds",
            backend: Backend::Postgres,
            claimed: true,
            read_seconds_ago: Some(100),
            left_seconds_ago: None,
            read_again: false,
            expected_cancelled: true,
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
            let poll = register_instance(store, location).await;
            let viewer = person(
                store,
                (&context, admin),
                ("orders-viewer", location),
                &[BuiltinRole::Viewer],
            )
            .await;
            let plan = plan_request(&["build", "orders"]);
            request_person_plan(
                store,
                (&context, viewer, &ExactKeyPlanner),
                (location, "development", &plan),
            )
            .await
            .expect("plan");
            let claimed = claim_when(store, location, (&poll, test_case.claimed)).await;
            let now = Utc::now();
            let ago = |seconds: Option<i64>| {
                Parameter::OptionalTime(seconds.map(|seconds| now - TimeDelta::seconds(seconds)))
            };
            execute_with(
                store,
                "UPDATE sqb_location_work SET requested_at=$2, last_polled_at=$3, left_at=$4 WHERE request_id=$1",
                vec![
                    Parameter::Id(plan.request_id),
                    Parameter::Time(now - TimeDelta::seconds(100)),
                    ago(test_case.read_seconds_ago),
                    ago(test_case.left_seconds_ago),
                ],
            )
            .await;
            OptionFuture::from(test_case.read_again.then(|| {
                read_person_plan_summary(
                    store,
                    (&context, viewer),
                    (location, "development", plan.request_id),
                )
            }))
            .await
            .transpose()
            .expect("read");
            let next = claim_location_work(store, location, &poll)
                .await
                .expect("claim");
            assert_eq!(
                (
                    plan_state(store, plan.request_id).await.0,
                    next.map(|claim| claim.request.request_id),
                ),
                (
                    json!(test_case.expected_cancelled.then_some("plan_cancelled")),
                    (!test_case.claimed && !test_case.expected_cancelled)
                        .then_some(plan.request_id),
                ),
                "{description}: a plan no one waits for is cancelled before the location takes it, and one someone still reads is planned",
                description = test_case.description
            );
            let progress = claimed.as_ref().map(|claimed| LocationWorkProgress {
                claim_id: claimed.claim_id,
                session_id: poll.session_id,
                step: "Planning".into(),
            });
            assert_eq!(
                late_reports_fenced(
                    store,
                    (location, plan.request_id),
                    (claimed.as_ref(), progress.as_ref())
                )
                .await,
                test_case.claimed.then_some(test_case.expected_cancelled),
                "{description}: the location's progress and result on a cancelled plan are refused, so it stops",
                description = test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_an_unfinished_plan_when_its_requester_cancels_or_leaves_it_then_only_their_own_plan_changes()
 {
    let test_cases = [
        PlanCancelTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_queue_full: true,
            expected_untouched: (None, false),
            expected_left: (None, true),
            expected_read_again: (None, false),
            expected_reread: [TransactionMode::Read],
            expected_cancelled: (Some("plan_cancelled"), false),
            expected_planned_anew: true,
            expected_colleague_plan: (None, false),
        },
        PlanCancelTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_queue_full: true,
            expected_untouched: (None, false),
            expected_left: (None, true),
            expected_read_again: (None, false),
            expected_reread: [TransactionMode::Read],
            expected_cancelled: (Some("plan_cancelled"), false),
            expected_planned_anew: true,
            expected_colleague_plan: (None, false),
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
            register_instance(store, location).await;
            let mut people = Vec::new();
            for name in [
                "orders-viewer",
                "orders-colleague",
                "orders-analyst",
                "orders-auditor",
                "orders-late",
            ] {
                people.push(
                    person(
                        store,
                        (&context, admin),
                        (name, location),
                        &[BuiltinRole::Viewer],
                    )
                    .await,
                );
            }
            let [viewer, colleague, analyst, auditor, late] = people[..] else {
                unreachable!("five people")
            };
            let plan = |person: Uuid, request: PlanRequest| {
                let context = &context;
                async move {
                    request_person_plan(
                        store,
                        (context, person, &ExactKeyPlanner),
                        (location, "development", &request),
                    )
                    .await
                }
            };
            let mine = plan_request(&["build", "orders"]);
            plan(viewer, mine.clone()).await.expect("viewer's plan");
            let theirs = plan_request(&["build", "orders"]);
            plan(colleague, theirs.clone())
                .await
                .expect("colleague's plan");
            for other in [analyst, auditor] {
                plan(other, plan_request(&["build", "products"]))
                    .await
                    .expect("queue has room");
            }
            queue_plans(store, (&context, admin), location, PLAN_QUEUE_LIMIT - 4).await;
            let full = plan(late, plan_request(&["build", "products"])).await;
            let key = |request: &PlanRequest| (location, "development", request.request_id);
            leave_person_plan(store, (&context, colleague), key(&mine))
                .await
                .expect("leave another's plan");
            cancel_person_plan(store, (&context, colleague), key(&mine))
                .await
                .expect("cancel another's plan");
            let untouched = plan_state(store, mine.request_id).await;
            leave_person_plan(store, (&context, viewer), key(&mine))
                .await
                .expect("leave");
            let left = plan_state(store, mine.request_id).await;
            read_person_plan_summary(store, (&context, viewer), key(&mine))
                .await
                .expect("read")
                .expect("the requester's plan");
            let read_again = plan_state(store, mine.request_id).await;
            let (_, reread) = begun(read_person_plan_summary(
                store,
                (&context, viewer),
                key(&mine),
            ))
            .await;
            cancel_person_plan(store, (&context, viewer), key(&mine))
                .await
                .expect("cancel");
            let cancelled = plan_state(store, mine.request_id).await;
            let again = plan(viewer, plan_request(&["build", "orders"]))
                .await
                .expect("the cancelled plan's place is free");
            assert_eq!(
                (
                    matches!(&full, Err(ControlError::Invalid(message)) if message.contains("already waiting")),
                    untouched,
                    left,
                    read_again,
                    reread,
                    cancelled,
                    again.applied && again.request_id != mine.request_id,
                    plan_state(store, theirs.request_id).await,
                ),
                (
                    test_case.expected_queue_full,
                    expected_state(test_case.expected_untouched),
                    expected_state(test_case.expected_left),
                    expected_state(test_case.expected_read_again),
                    test_case.expected_reread.to_vec(),
                    expected_state(test_case.expected_cancelled),
                    test_case.expected_planned_anew,
                    expected_state(test_case.expected_colleague_plan),
                ),
                "{}: another person's leave or cancel changes nothing; leaving is undone by reading; reading again within seconds takes no writer turn; cancelling frees the plan's place in the full queue, which planning the same command again takes with a new plan; a colleague's plan of the same command is untouched",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
