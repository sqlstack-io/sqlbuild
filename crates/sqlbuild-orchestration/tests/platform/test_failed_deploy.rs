//! A person reading a target's health sees its failed deploy: the newest load that failed after the current publication, until a later one publishes.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::close_test_store;
use crate::control_store::tests::store_helpers::open_test_store;
use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::health::read_person_location_health::read_person_location_health;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use crate::platform::tests::test_types::FailedDeployTestCase;
use crate::runs::models::RunLogRetention;
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::models::ServerPoolCaps;

#[test]
fn given_a_failed_load_after_a_publication_when_people_read_health_then_it_is_the_failed_deploy_until_a_later_publication()
 {
    let expected_failed = json!([
        {"git_revision": "9c4b2d1", "image_id": "sha256:9c4b2d18e07f",
            "error": "job loaders_job: path selectors require an explicit root", "rules": null},
        null
    ]);
    let test_cases = [
        FailedDeployTestCase {
            description: "SQLite health",
            backend: Backend::Sqlite,
            expected_failed: expected_failed.clone(),
        },
        FailedDeployTestCase {
            description: "PostgreSQL health",
            backend: Backend::Postgres,
            expected_failed,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location_id = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let audit = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let person = bootstrap_user(store, &audit, "orders-admin")
                .await
                .expect("person");
            let mut input = snapshot(location_id);
            publish_snapshot(store, &input).await.expect("generation 1");
            let failure = LocationHealthReport {
                event_id: Uuid::now_v7(),
                session_id: Uuid::now_v7(),
                target: "development".into(),
                health: LocationHealth::CompileFailed {
                    generation: 2,
                    rules: None,
                    error: Some("job loaders_job: path selectors require an explicit root".into()),
                    git_revision: Some("9c4b2d1".into()),
                    image_id: Some("sha256:9c4b2d18e07f".into()),
                },
            };
            report_location_health(store, location_id, &failure)
                .await
                .expect("failed load");
            let caps = ServerPoolCaps::default();
            let failed_deploy = || async {
                let read = read_person_location_health(
                    store,
                    (&audit, person),
                    (location_id, "development"),
                    (DefaultRole::None, &caps, RunLogRetention::default()),
                )
                .await
                .expect("person health");
                read.failed_deploy.map(|failed| {
                    let mut shown = json!(failed);
                    shown
                        .as_object_mut()
                        .expect("failed deploy object")
                        .remove("attempted_at");
                    shown
                })
            };
            let failing = failed_deploy().await;
            input.generation = 2;
            publish_snapshot(store, &input).await.expect("generation 2");
            assert_eq!(
                json!([failing, failed_deploy().await]),
                test_case.expected_failed,
                "{}: the failed load with its commit and image, then none once a later generation publishes",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
