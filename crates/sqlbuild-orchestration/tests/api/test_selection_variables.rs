//! A target's published variables reach people by name, with their values only for one with view.sql.

use serde_json::json;
use uuid::Uuid;

use crate::api::tests::test_types::SelectionVariablesTestCase;
use crate::authorization::main::people::bootstrap_user::bootstrap_user;
use crate::authorization::main::roles::assign_builtin_role::assign_builtin_role;
use crate::credentials::main::identities::create_principal::create_principal;
use crate::credentials::models::{AuditContext, BuiltinRole, DefaultRole, RoleAssignmentRequest};
use crate::credentials::tests::location_helpers::create_location;
use crate::runs::main::requests::read_selection_variables::read_selection_variables;
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::errors::ControlError;
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_published_variables_when_people_read_them_then_each_lists_who_sets_and_reads_it() {
    let test_cases = [
        SelectionVariablesTestCase {
            description: "SQLite variables",
            backend: Backend::Sqlite,
        },
        SelectionVariablesTestCase {
            description: "PostgreSQL variables",
            backend: Backend::Postgres,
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
                read_selection_variables(
                    store,
                    (&audit, person),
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
                (read_back.any_readers, json!(read_back.variables)),
                (
                    1,
                    json!([
                        {"name": "batch_size", "declared": false, "description": null, "allowed": null, "project_default": null, "target_value": null, "jobs": [{"job": "nightly", "value": 500}], "read_by": 0},
                        {"name": "currency", "declared": false, "description": null, "allowed": null, "project_default": null, "target_value": null, "jobs": [], "read_by": 1},
                        {"name": "lookback_days", "declared": true, "description": "Days of orders to reload.", "allowed": [3, 7, 14], "project_default": 3, "target_value": null, "jobs": [{"job": "nightly", "value": 7}], "read_by": 2},
                        {"name": "region", "declared": true, "description": null, "allowed": null, "project_default": "eu", "target_value": "us", "jobs": [], "read_by": 0},
                    ])
                ),
                "{}: declared, target, job-only and read-only variables by name, with every value",
                test_case.description
            );
            let viewer = create_principal(store, &audit, "orders-viewer")
                .await
                .expect("viewer");
            assign_builtin_role(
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
                        .map(|v| (&v.name, &v.project_default, &v.target_value, &v.jobs))
                        .collect::<Vec<_>>()
                ),
                json!([
                    ["batch_size", null, null, [{"job": "nightly", "value": "[REDACTED]"}]],
                    ["currency", null, null, []],
                    ["lookback_days", "[REDACTED]", null, [{"job": "nightly", "value": "[REDACTED]"}]],
                    ["region", "[REDACTED]", "[REDACTED]", []],
                ]),
                "{}: without view.sql every value is withheld, and an unset one stays unset",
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
