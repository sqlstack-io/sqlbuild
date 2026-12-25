//! A person listing publications sees what changed in each changed node: compiled-only changes, the parts of its source or config that changed, and its columns.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::close_test_store;
use crate::control_store::tests::store_helpers::open_test_store;
use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::models::SqlRunHost;
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::tests::helpers::model;
use crate::snapshots::tests::test_types::ChangeDetailTestCase;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::snapshots::main::list_person_snapshots::list_person_snapshots;

#[test]
fn given_a_second_publication_when_people_list_publications_then_each_changed_node_says_what_changed()
 {
    let expected_changes = json!([
        {"change_kind": "changed", "subject_key": "customers", "compiled_only": false,
            "detail": "SQL changed", "columns": [
                {"name": "email", "change_kind": "added", "detail": "VARCHAR"},
                {"name": "id", "change_kind": "changed", "detail": "INTEGER → BIGINT"},
                {"name": "name", "change_kind": "removed", "detail": "VARCHAR"}]},
        {"change_kind": "changed", "subject_key": "inventory", "compiled_only": false,
            "detail": "Config changed", "columns": []},
        {"change_kind": "changed", "subject_key": "orders", "compiled_only": true,
            "detail": null, "columns": []},
        {"change_kind": "removed", "subject_key": "products", "compiled_only": false,
            "detail": null, "columns": []}
    ]);
    let test_cases = [
        ChangeDetailTestCase {
            description: "SQLite publications",
            backend: Backend::Sqlite,
            expected_changes: expected_changes.clone(),
        },
        ChangeDetailTestCase {
            description: "PostgreSQL publications",
            backend: Backend::Postgres,
            expected_changes,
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
            let columns =
                json!([{"name": "id", "type": "INTEGER"}, {"name": "name", "type": "VARCHAR"}]);
            let mut first = snapshot(location_id);
            for (name, node) in [
                (
                    "customers",
                    model(
                        json!({"columns": columns}),
                        ("select id, name", "select id, name"),
                    ),
                ),
                (
                    "inventory",
                    model(
                        json!({"config": {"materialized": "table"}}),
                        ("select 1", "select 1"),
                    ),
                ),
                (
                    "orders",
                    model(json!({}), ("select @money(1)", "select round(1, 2)")),
                ),
            ] {
                first.nodes.insert(name.into(), node);
            }
            publish_snapshot(store, &first)
                .await
                .expect("first publication");
            let mut second = first.clone();
            second.generation += 1;
            second.nodes.remove("products");
            for (name, node) in [
                (
                    "customers",
                    model(
                        json!({"columns": [{"name": "id", "type": "BIGINT"}, {"name": "email", "type": "VARCHAR"}]}),
                        ("select id, email", "select id, email"),
                    ),
                ),
                (
                    "inventory",
                    model(
                        json!({"config": {"materialized": "view"}}),
                        ("select 1", "select 1"),
                    ),
                ),
                (
                    "orders",
                    model(json!({}), ("select @money(1)", "select round(1, 3)")),
                ),
            ] {
                second.nodes.insert(name.into(), node);
            }
            publish_snapshot(store, &second)
                .await
                .expect("second publication");
            let listed = list_person_snapshots::<Action, SqlRunHost>(
                store,
                (&audit, person),
                ((location_id, "development"), 1),
                DefaultRole::None,
            )
            .await
            .expect("publications");
            assert_eq!(
                json!(listed[0].changes),
                test_case.expected_changes,
                "{}: a compiled-only change, a SQL change with its columns, a config change, and a removal",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
