// A clone or janitor job's plan freezes exactly the request that launching the job freezes.

use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::api::tests::plans_helpers::{ask, plan_request, register_instance};
use crate::api::tests::test_types::JobPlanTestCase;
use crate::authorization::main::people::bootstrap_user::bootstrap_user;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::models::LocationWork;
use crate::runs::main::requests::request_person_run::request_person_run;
use crate::runs::models::{JobRunRequest, PersonRunRequest, RunCommand, RunRequest};
use crate::runs::models::{PlanJob, PlanRequest};
use crate::runs::tests::helpers::{json_column, rows, snapshot};
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::models::Parameter;

#[test]
fn given_a_clone_or_janitor_job_when_planned_and_launched_then_the_plan_freezes_exactly_what_the_launch_runs()
 {
    let clone = r#"{"clone": {"from": "production", "hard_copy": true}}"#;
    let janitor = r#"{"janitor": {"retention_days": 0}}"#;
    let test_cases = [
        JobPlanTestCase {
            description: "SQLite clone job copying data",
            selection: r#"["orders"]"#,
            backend: Backend::Sqlite,
            work: clone,
            expected_command: RunCommand::Clone,
            expected_settings: r#"{"from_target": "production", "hard_copy": true}"#,
        },
        JobPlanTestCase {
            description: "SQLite janitor job",
            selection: "[]",
            backend: Backend::Sqlite,
            work: janitor,
            expected_command: RunCommand::Janitor,
            expected_settings: r#"{"auto_approve": true, "retention_days": 0}"#,
        },
        JobPlanTestCase {
            description: "PostgreSQL clone job copying data",
            selection: r#"["orders"]"#,
            backend: Backend::Postgres,
            work: clone,
            expected_command: RunCommand::Clone,
            expected_settings: r#"{"from_target": "production", "hard_copy": true}"#,
        },
        JobPlanTestCase {
            description: "PostgreSQL janitor job",
            selection: "[]",
            backend: Backend::Postgres,
            work: janitor,
            expected_command: RunCommand::Janitor,
            expected_settings: r#"{"auto_approve": true, "retention_days": 0}"#,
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
            let work: serde_json::Value = serde_json::from_str(test_case.work).expect("work");
            let selection: serde_json::Value =
                serde_json::from_str(test_case.selection).expect("selection");
            let mut input = snapshot(location);
            input.documents.insert(
                "jobs".into(),
                json!({"nightly_copy": {"description": "Copy or tidy", "selection": selection, "work": work}}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let poll = register_instance(store, location).await;
            let owner = (&context, admin);
            let job = PlanJob {
                job_key: "nightly_copy".into(),
                select: Vec::new(),
                exclude: Vec::new(),
            };
            let planned = PlanRequest {
                job: Some(job.clone()),
                ..plan_request(&[])
            };
            ask(store, owner, location, &planned)
                .await
                .expect("plan the job");
            let claimed = claim_location_work(store, location, &poll)
                .await
                .expect("claim")
                .expect("job plan");
            let LocationWork::Plan {
                selection,
                settings,
                previews,
                job: planned_job,
                ..
            } = &claimed.request.work
            else {
                panic!(
                    "{description}: plan work",
                    description = test_case.description
                );
            };
            let launch = JobRunRequest {
                run_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                job_key: "nightly_copy".into(),
                reason: "Run what the plan showed".into(),
                priority: 0,
                window: None,
                full_refresh: false,
                select: Vec::new(),
                exclude: Vec::new(),
            };
            request_person_run(
                store,
                owner,
                PersonRunRequest::Job(&ExactKeyPlanner, &launch),
            )
            .await
            .expect("launch the job");
            let stored = rows(
                store,
                "SELECT request_json FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(launch.run_id)],
            )
            .await;
            let launched: RunRequest =
                serde_json::from_value(json_column(&stored[0]["request_json"])).expect("frozen");
            let expected_settings: BTreeMap<String, serde_json::Value> =
                serde_json::from_str(test_case.expected_settings).expect("settings");
            assert_eq!(
                (selection, settings, *previews),
                (&launched.selection, &launched.settings, launched.command),
                "{description}: the plan freezes the launch's own nodes, flags and command",
                description = test_case.description
            );
            assert_eq!(
                (launched.command, &launched.settings, planned_job.as_ref()),
                (test_case.expected_command, &expected_settings, Some(&job)),
                "{description}: the job's own flags, not a command's, reach the location",
                description = test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
