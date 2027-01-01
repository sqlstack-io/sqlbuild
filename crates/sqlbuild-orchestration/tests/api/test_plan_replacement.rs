//! A person who plans again while their plan is unfinished follows it with the same command and replaces it with another.

use std::collections::BTreeMap;

use futures_util::future::OptionFuture;
use serde_json::json;
use uuid::Uuid;

use crate::api::tests::plans_helpers::{
    claim_when, late_reports_fenced, person, plan_request, queue_plans, register_instance,
};
use crate::api::tests::test_types::PlanReplaceTestCase;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::constants::PLAN_QUEUE_LIMIT;
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::main::work::complete_location_work::complete_location_work;
use crate::platform::models::{LocationWorkOutcome, LocationWorkResult};
use crate::runs::main::requests::request_person_plan::request_person_plan;
use crate::runs::models::PlanRequest;
use crate::runs::tests::helpers::{json_column, republish_customers, rows, snapshot};
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::platform::models::LocationWorkProgress;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::Parameter;

#[test]
fn given_an_unfinished_plan_when_its_person_plans_again_then_the_same_command_follows_it_and_another_replaces_it()
 {
    let test_cases = [
        PlanReplaceTestCase {
            description: "SQLite, a plan still queued replaced by another command",
            backend: Backend::Sqlite,
            first_fresh: false,
            claimed: false,
            republished: false,
            expected_followed: true,
            replacement: (&["build", "--select", "customers"], false),
            expected_late_reports_fenced: None,
        },
        PlanReplaceTestCase {
            description: "PostgreSQL, a fresh plan the location took, followed by a plain request and replaced by another command",
            backend: Backend::Postgres,
            first_fresh: true,
            claimed: true,
            republished: false,
            expected_followed: true,
            replacement: (&["build", "--select", "customers"], false),
            expected_late_reports_fenced: Some(true),
        },
        PlanReplaceTestCase {
            description: "SQLite, a plan the location took replaced by a fresh plan of its command",
            backend: Backend::Sqlite,
            first_fresh: false,
            claimed: true,
            republished: false,
            expected_followed: true,
            replacement: (&["build", "--select", "orders"], true),
            expected_late_reports_fenced: Some(true),
        },
        PlanReplaceTestCase {
            description: "PostgreSQL, a plan of an older publication replaced by the same command, then by another",
            backend: Backend::Postgres,
            first_fresh: false,
            claimed: false,
            republished: true,
            expected_followed: false,
            replacement: (&["build", "--select", "customers"], false),
            expected_late_reports_fenced: None,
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
            let mut published = snapshot(location);
            publish_snapshot(store, &published).await.expect("publish");
            let poll = register_instance(store, location).await;
            let owner = (&context, admin);
            let mut people = Vec::new();
            for name in [
                "orders-viewer",
                "orders-colleague",
                "orders-analyst",
                "orders-auditor",
                "orders-late",
            ] {
                people.push(person(store, owner, (name, location), &[BuiltinRole::Viewer]).await);
            }
            let [viewer, colleague, analyst, auditor, late] = people[..] else {
                unreachable!("five people")
            };
            let audit = &context;
            let plan = |person: Uuid, request: PlanRequest| async move {
                request_person_plan(
                    store,
                    (audit, person, &ExactKeyPlanner),
                    (location, "development", &request),
                )
                .await
                .map(|accepted| (accepted, request.request_id))
            };
            let first = PlanRequest {
                fresh: test_case.first_fresh,
                ..plan_request(&["build", "--select", "orders"])
            };
            plan(viewer, first.clone()).await.expect("first plan");
            let claimed = claim_when(store, location, (&poll, test_case.claimed)).await;
            OptionFuture::from(
                test_case
                    .republished
                    .then(|| republish_customers(store, &mut published, 2)),
            )
            .await;
            let (followed, _) = plan(viewer, plan_request(&["build", "--select", "orders"]))
                .await
                .expect("same command");
            let (colleagues, colleague_request) =
                plan(colleague, plan_request(&["build", "--select", "orders"]))
                    .await
                    .expect("colleague's plan");
            let mut queued = vec![colleague_request];
            for other in [analyst, auditor] {
                let (_, request_id) = plan(other, plan_request(&["build", "--select", "products"]))
                    .await
                    .expect("queue has room");
                queued.push(request_id);
            }
            let (command, fresh) = test_case.replacement;
            let (replaced, replacement) = plan(
                viewer,
                PlanRequest {
                    fresh,
                    ..plan_request(command)
                },
            )
            .await
            .expect("a replacement takes the place of the plan it replaces");
            queued.push(replacement);
            queued.extend(
                queue_plans(store, owner, location, PLAN_QUEUE_LIMIT - 4)
                    .await
                    .into_iter()
                    .map(|(_, request_id)| request_id),
            );
            let full = plan(late, plan_request(&["build", "--select", "products"])).await;
            let first_plan = || async {
                rows(
                    store,
                    "SELECT result_json, completed_at FROM sqb_location_work WHERE request_id=$1",
                    vec![Parameter::Id(first.request_id)],
                )
                .await
                .first()
                .map(|row| {
                    (
                        json_column(&row["result_json"])["outcome"]["document"]["error"]["code"]
                            .clone(),
                        !row["completed_at"].is_null(),
                    )
                })
            };
            assert_eq!(
                (
                    (followed.applied, followed.request_id == first.request_id),
                    colleagues.applied && colleague_request != first.request_id,
                    replaced.applied,
                    matches!(&full, Err(ControlError::Invalid(message)) if message.contains("already waiting")),
                    first_plan().await,
                ),
                (
                    (!test_case.expected_followed, test_case.expected_followed),
                    true,
                    true,
                    true,
                    Some((json!("plan_replaced"), true)),
                ),
                "{description}: planning the same command again follows the person's plan of the current publication and no one else's; another command replaces it, freeing its place in the full queue",
                description = test_case.description
            );
            let progress = claimed.as_ref().map(|claimed| LocationWorkProgress {
                claim_id: claimed.claim_id,
                session_id: poll.session_id,
                step: "Planning".into(),
            });
            assert_eq!(
                (
                    late_reports_fenced(
                        store,
                        (location, first.request_id),
                        (claimed.as_ref(), progress.as_ref())
                    )
                    .await,
                    first_plan().await,
                ),
                (
                    test_case.expected_late_reports_fenced,
                    Some((json!("plan_replaced"), true)),
                ),
                "{description}: the location's late result and progress on the replaced plan are refused",
                description = test_case.description
            );
            let session_id = poll.session_id;
            let mut taken = Vec::new();
            for _ in 0..=queued.len() {
                let claim = claim_location_work(store, location, &poll)
                    .await
                    .expect("claim");
                taken.push(claim.as_ref().map(|claim| claim.request.request_id));
                OptionFuture::from(claim.map(|claim| async move {
                    let result = LocationWorkResult {
                        claim_id: claim.claim_id,
                        session_id,
                        outcome: LocationWorkOutcome::Plan {
                            document: json!({"models": []}),
                            diffs: BTreeMap::new(),
                        },
                    };
                    complete_location_work(store, (location, claim.request.request_id), &result)
                        .await
                        .expect("complete")
                }))
                .await;
            }
            assert_eq!(
                taken,
                queued
                    .iter()
                    .copied()
                    .map(Some)
                    .chain([None])
                    .collect::<Vec<_>>(),
                "{description}: the location plans every other plan in turn, never the replaced one",
                description = test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
