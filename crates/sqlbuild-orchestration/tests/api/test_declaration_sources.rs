//! A job's and a trigger's published source reads with the job and the trigger list, from the current snapshot; the job's needs view.sql.

use serde_json::json;
use uuid::Uuid;

use crate::api::tests::test_types::DeclarationSourcesTestCase;
use crate::authorization::main::people::bootstrap_user::bootstrap_user;
use crate::credentials::main::identities::create_principal::create_principal;
use crate::credentials::models::{AuditContext, DefaultRole};
use crate::credentials::tests::location_helpers::create_location;
use crate::declarations::main::list_person_triggers::list_person_triggers;
use crate::declarations::main::read_person_job::read_person_job;
use crate::declarations::models::ServerPoolCaps;
use crate::scheduler::tests::contracts::ticks::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_a_published_declarations_document_when_people_read_the_job_and_triggers_then_each_carries_its_source_until_a_snapshot_without_one()
 {
    let job = json!({"source_file": "orchestration/jobs/orders.toml", "line": 1,
        "code": "name = \"orders\"\nselect = \"orders\""});
    let trigger = json!({"source_file": "orchestration/jobs/orders.toml", "line": 3,
        "code": "[schedule]\ncalendar = \"month_start\""});
    let test_cases = [
        DeclarationSourcesTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_job: job.clone(),
            expected_trigger: trigger.clone(),
        },
        DeclarationSourcesTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_job: job,
            expected_trigger: trigger,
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
            let mut input = snapshot(location);
            input.documents.insert(
                "declarations".into(),
                json!({"jobs": {"orders": test_case.expected_job},
                    "triggers": {"daily_orders": test_case.expected_trigger}}),
            );
            publish_snapshot(store, &input).await.expect("publication");
            let audit = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let administrator = bootstrap_user(store, &audit, "orders-admin")
                .await
                .expect("administrator");
            let caps = ServerPoolCaps::default();
            let read = || async {
                let job = read_person_job(
                    store,
                    (&audit, administrator),
                    (location, "development", "orders"),
                    (DefaultRole::None, &caps),
                )
                .await
                .expect("person job")
                .expect("published job");
                let triggers = list_person_triggers(
                    store,
                    (&audit, administrator),
                    (location, "development"),
                    DefaultRole::None,
                )
                .await
                .expect("person triggers");
                (
                    json!(job.declaration),
                    json!(
                        triggers
                            .into_iter()
                            .map(|record| (record.trigger.name, record.declaration))
                            .collect::<Vec<_>>()
                    ),
                )
            };
            let viewer = create_principal(store, &audit, "orders-viewer")
                .await
                .expect("viewer");
            let viewed = read_person_job(
                store,
                (&audit, viewer),
                (location, "development", "orders"),
                (DefaultRole::Viewer, &caps),
            )
            .await
            .expect("viewer job")
            .expect("published job");
            assert_eq!(
                json!(viewed.declaration),
                json!(null),
                "{}: without view.sql the job's source, which holds its variable values, stays hidden",
                test_case.description
            );
            assert_eq!(
                read().await,
                (
                    test_case.expected_job.clone(),
                    json!([["daily_orders", test_case.expected_trigger]])
                ),
                "{}: the job and its schedule carry their published source",
                test_case.description
            );
            input.generation = 2;
            input.documents.remove("declarations");
            publish_snapshot(store, &input)
                .await
                .expect("publication without sources");
            assert_eq!(
                read().await,
                (json!(null), json!([["daily_orders", null]])),
                "{}: a snapshot published without sources shows none",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
