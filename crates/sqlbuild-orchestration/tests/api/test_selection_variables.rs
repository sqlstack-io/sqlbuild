//! A target's published variables reach people by name, with their values only for one with view.sql.

use crate::authorization::models::Action;
use serde_json::json;
use uuid::Uuid;

use crate::api::tests::helpers::{read_back_view, withheld_view};
use crate::api::tests::test_types::SelectionVariablesTestCase;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::exact_key_selection;
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::administrators::assign_builtin_role::assign_builtin_role;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::RoleAssignmentRequest;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::runs::main::requests::read_selection_variables::read_selection_variables;
use dagnet_store::store::errors::ControlError;

#[test]
fn given_published_variables_when_people_read_them_then_each_lists_who_sets_and_reads_it() {
    let test_cases = [
        SelectionVariablesTestCase {
            description: "SQLite variables",
            backend: Backend::Sqlite,
            expected_read_back: read_back_view(),
            expected_withheld: withheld_view(),
        },
        SelectionVariablesTestCase {
            description: "PostgreSQL variables",
            backend: Backend::Postgres,
            expected_read_back: read_back_view(),
            expected_withheld: withheld_view(),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let audit = AuditContext {
                actor: "test-admin".into(),
                granting_role: "admin".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let location_id = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let admin = bootstrap_user(store, &audit, "orders-admin")
                .await
                .expect("administrator");
            let read = |person: Uuid| {
                read_selection_variables::<Action, _>(
                    store,
                    (exact_key_selection(), (&audit, person)),
                    (location_id, "development"),
                    DefaultRole::None,
                )
            };
            let before = read(admin).await.expect("read before a publish");
            assert_eq!(
                (before.snapshot_id, before.variables.len()),
                (None, 0),
                "{}: nothing is published yet",
                test_case.description
            );
            let mut input = snapshot(location_id);
            input.documents.insert(
                "jobs".into(),
                json!({
                    "nightly": {"description": "Nightly orders", "selection": ["orders"], "settings": {"vars": {"lookback_days": 7, "batch_size": 500}}},
                    "hourly": {"description": "Hourly orders", "selection": ["orders"]},
                }),
            );
            input.documents.insert(
                "variables".into(),
                json!({
                    "values": {"lookback_days": 3, "region": "eu"},
                    "declarations": {"lookback_days": {"description": "Days of orders to reload.", "allowed": [3, 7, 14]}},
                    "target_values": {"region": "us"},
                    "readers": {"lookback_days": ["model:orders", "model:inventory"], "currency": ["model:products"]},
                    "python_readers": ["asset:customers"],
                }),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let read_back = read(admin).await.expect("variables");
            assert_eq!(
                json!([read_back.any_readers, read_back.variables]),
                test_case.expected_read_back,
                "{}: declared, target, job-only and read-only variables by name, with every value",
                test_case.description
            );
            let viewer = create_principal(store, &audit, "orders-viewer")
                .await
                .expect("viewer");
            assign_builtin_role::<Action>(
                store,
                (&audit, admin),
                &RoleAssignmentRequest {
                    principal_id: viewer,
                    role: BuiltinRole::Viewer.into(),
                    location_id: Some(location_id),
                    target: Some("development".into()),
                    revoke: false,
                },
            )
            .await
            .expect("viewer role");
            let withheld = read(viewer).await.expect("variables for a viewer");
            assert_eq!(
                json!(
                    withheld
                        .variables
                        .iter()
                        .map(|v| (
                            &v.name,
                            &v.allowed,
                            &v.project_default,
                            &v.target_value,
                            &v.jobs
                        ))
                        .collect::<Vec<_>>()
                ),
                test_case.expected_withheld,
                "{}: without view.sql every value and allowed list is withheld, and an unset one stays unset",
                test_case.description
            );
            let stranger = create_principal(store, &audit, "orders-stranger")
                .await
                .expect("person");
            assert!(
                matches!(read(stranger).await, Err(ControlError::Denied { .. })),
                "{}: variables need view on every node",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
