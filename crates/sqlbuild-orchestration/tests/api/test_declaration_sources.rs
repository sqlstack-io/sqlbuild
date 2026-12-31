//! A job's and a trigger's published source reads with the job and the trigger list, from the current snapshot; a job's or a sensor's needs view.sql.

use serde_json::json;
use uuid::Uuid;

use crate::api::tests::test_types::DeclarationSourcesTestCase;
use crate::authorization::models::Action;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::close_test_store;
use crate::control_store::tests::store_helpers::open_test_store;
use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::models::SqlRunHost;
use crate::scheduler::tests::contracts::ticks::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::main::list_person_triggers::list_person_triggers;
use dagnet_server::declarations::main::read_person_job::read_person_job;
use dagnet_server::declarations::models::ServerJobConcurrencyCaps;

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
            let sensor = json!({"source_file": "orchestration/sensors.py", "line": 4,
                "code": "@sensor(job=\"orders\")\ndef new_orders(context):\n    return context.query(\"select max(id) from raw.orders\")"});
            let mut input = snapshot(location);
            input.documents.get_mut("triggers").expect("triggers")["new_orders"] = json!({
                "description": "Refresh orders on new rows", "function": "new_orders", "code_hash": "v1",
                "timeout_seconds": 60, "when": {"kind": "platform_event", "kinds": ["tick_overdue"]},
                "minimum_interval_seconds": 1});
            input.documents.insert(
                "declarations".into(),
                json!({"jobs": {"orders": test_case.expected_job},
                    "triggers": {"daily_orders": test_case.expected_trigger, "new_orders": sensor}}),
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
            let caps = ServerJobConcurrencyCaps::default();
            let viewer = create_principal(store, &audit, "orders-viewer")
                .await
                .expect("viewer");
            let (audit, caps) = (&audit, &caps);
            let read = |principal, role| async move {
                let job = read_person_job::<Action, SqlRunHost>(
                    store,
                    (audit, principal),
                    (location, "development", "orders"),
                    (role, caps),
                )
                .await
                .expect("person job")
                .expect("published job");
                let triggers = list_person_triggers::<Action, SqlRunHost>(
                    store,
                    (audit, principal),
                    (location, "development"),
                    role,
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
            assert_eq!(
                read(administrator, DefaultRole::None).await,
                (
                    test_case.expected_job.clone(),
                    json!([
                        ["daily_orders", test_case.expected_trigger],
                        ["new_orders", sensor]
                    ])
                ),
                "{}: the job, its schedule and the sensor carry their published source",
                test_case.description
            );
            assert_eq!(
                read(viewer, DefaultRole::Viewer).await,
                (
                    json!(null),
                    json!([
                        ["daily_orders", test_case.expected_trigger],
                        ["new_orders", null]
                    ])
                ),
                "{}: without view.sql only the schedule's source shows; the job's and the sensor's can hold values and SQL",
                test_case.description
            );
            input.generation = 2;
            input.documents.remove("declarations");
            publish_snapshot(store, &input)
                .await
                .expect("publication without sources");
            assert_eq!(
                read(administrator, DefaultRole::None).await,
                (
                    json!(null),
                    json!([["daily_orders", null], ["new_orders", null]])
                ),
                "{}: a snapshot published without sources shows none",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
