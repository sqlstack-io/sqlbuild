//! A group's dry run and plan freeze each member as the group's run builds it, the dry run refusing an ad-hoc launch, and each member counts what the members it waits for build.

use serde_json::json;
use uuid::Uuid;

use crate::api::tests::plans_helpers::{ask, plan_request, register_instance};
use crate::api::tests::test_types::GroupFreezeTestCase;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::models::LocationWork;
use crate::runs::main::requests::check_adhoc_run::check_adhoc_run;
use crate::runs::models::AdhocCheckRequest;
use crate::runs::tests::helpers::group_snapshot;
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::models::AuditContext;

#[test]
fn given_a_group_whose_members_conflict_or_wait_when_dry_run_and_planned_then_each_member_freezes_alone()
 {
    let expected_upstream: &[(&str, &[&str])] = &[
        ("staging_job", &[]),
        ("stock_job", &[]),
        ("marts_job", &["customers"]),
        ("reports_job", &["customers", "orders"]),
    ];
    let refusal = "marts_job: missing is not available for ad-hoc runs";
    let launch_refusal = "S028: job_group:nightly_job_group is a job group, which an ad-hoc run would \
                          build as one build; run the group instead (its Run, or job_key \
                          \"nightly_job_group\"), which builds each member as its own build";
    let test_cases = [
        GroupFreezeTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_upstream,
            expected_member_refusal: refusal,
            expected_launch_refusal: launch_refusal,
        },
        GroupFreezeTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_upstream,
            expected_member_refusal: refusal,
            expected_launch_refusal: launch_refusal,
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
            let owner = (&context, admin);
            let dry_run = |command: &[&str]| AdhocCheckRequest {
                location_id: location,
                target: "development".into(),
                command: command.iter().map(|token| (*token).to_owned()).collect(),
                priority: 0,
            };

            let mut conflicting = group_snapshot(
                location,
                &[
                    ("staging_job", "customers", &[]),
                    ("marts_job", "orders", &["staging_job"]),
                    ("stock_job", "inventory", &[]),
                ],
            );
            let jobs = conflicting.documents.get_mut("jobs").expect("jobs");
            jobs["staging_job"]["selection"] = json!(["customers", "products"]);
            jobs["staging_job"]["settings"] = json!({"warehouse": "STAGING_XS"});
            jobs["stock_job"]["selection"] = json!(["inventory", "products"]);
            jobs["stock_job"]["settings"] = json!({"warehouse": "STOCK_M"});
            conflicting.documents.get_mut("groups").expect("groups")["nightly_job_group"]["selection"] =
                json!(["customers", "inventory", "orders", "products"]);
            publish_snapshot(store, &conflicting)
                .await
                .expect("publish");
            let checked = check_adhoc_run(
                store,
                owner,
                &ExactKeyPlanner,
                &dry_run(&["build", "--select", "job_group:nightly_job_group"]),
            )
            .await
            .expect("dry run");
            assert_eq!(
                (checked.error, checked.selection),
                (
                    None,
                    vec![
                        "customers".to_owned(),
                        "inventory".to_owned(),
                        "orders".to_owned(),
                        "products".to_owned()
                    ]
                ),
                "{description}: members giving a shared node different warehouses dry-run one by one",
                description = test_case.description
            );
            assert_eq!(
                (
                    checked.launchable,
                    checked
                        .permissions
                        .first()
                        .map(|launching| (launching.allowed, launching.reason.as_deref())),
                ),
                (
                    false,
                    Some((false, Some(test_case.expected_launch_refusal)))
                ),
                "{description}: the dry run refuses launching the group ad hoc as the launch does",
                description = test_case.description
            );
            let refused = check_adhoc_run(
                store,
                owner,
                &ExactKeyPlanner,
                &dry_run(&["build", "--select", "job_group:nightly_job_group,missing"]),
            )
            .await
            .expect("dry run");
            assert_eq!(
                (refused.error.as_deref(), refused.launchable),
                (Some(test_case.expected_member_refusal), false),
                "{description}: a refused member is named",
                description = test_case.description
            );

            let location = create_location(store, "nightly", "test-owner")
                .await
                .expect("location");
            let chained = group_snapshot(
                location,
                &[
                    ("staging_job", "customers", &[]),
                    ("marts_job", "orders", &["staging_job"]),
                    ("reports_job", "products", &["marts_job"]),
                    ("stock_job", "inventory", &[]),
                ],
            );
            publish_snapshot(store, &chained).await.expect("publish");
            let poll = register_instance(store, location).await;
            ask(
                store,
                owner,
                location,
                &plan_request(&["build", "--select", "job_group:nightly_job_group"]),
            )
            .await
            .expect("plan group");
            let claimed = claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("group plan");
            let LocationWork::Plan { members, .. } = &claimed.request.work else {
                panic!(
                    "{description}: plan work",
                    description = test_case.description
                );
            };
            let upstream: Vec<(&str, Vec<&str>)> = members
                .iter()
                .map(|member| {
                    (
                        member.job.as_str(),
                        member.upstream.iter().map(String::as_str).collect(),
                    )
                })
                .collect();
            let expected: Vec<(&str, Vec<&str>)> = test_case
                .expected_upstream
                .iter()
                .map(|(job, nodes)| (*job, nodes.to_vec()))
                .collect();
            assert_eq!(
                upstream,
                expected,
                "{description}: only what the members a member waits for build counts as built",
                description = test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
