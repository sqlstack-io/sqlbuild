//! A catalog page's old-name views come from the mirror: every recorded step of each move whose old name is in that namespace, and nothing of other namespaces.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::tests::warehouse_history_helpers::seed_target;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::warehouse_metadata::main::ingest::ingest_migrations::ingest_migrations;
use crate::warehouse_metadata::main::ingest::ingest_old_name_views::ingest_old_name_views;
use crate::warehouse_metadata::main::location_reads::read_compatibility_views::read_compatibility_views;
use crate::warehouse_metadata::models::{
    CompatibilityViewsRead, MetadataBatch, WarehouseStateLocation,
};
use crate::warehouse_metadata::tests::helpers::history_record;

/// Move `id` of `name` out of `schema`, recorded in `main`.
fn move_record(id: &str, (name, schema): (&str, &str)) -> Value {
    let mut record = history_record("migration_history.json");
    record["event_id"] = json!(id);
    record["origin_schema"] = json!(schema);
    record["origin_name"] = json!(name);
    record
}

/// Step `id`, of type `event_type`, of move `move_id`'s old-name view of `name` in `schema`.
fn view_step((id, move_id): (&str, &str), (name, schema): (&str, &str), event_type: &str) -> Value {
    let mut record = history_record("old_name_history.json");
    record["event_id"] = json!(id);
    record["migration_event_id"] = json!(move_id);
    record["event_type"] = json!(event_type);
    record["old_schema"] = json!(schema);
    record["old_name"] = json!(name);
    record
}

fn batch(session_id: Uuid, kind: &str, records: Vec<Value>) -> MetadataBatch {
    serde_json::from_value(
        json!({"kind": kind, "session_id": session_id, "generation": 1, "records": records}),
    )
    .expect("batch")
}

/// The move and step ids the server answers for each namespace, after two moves out of `legacy` and one out of `staging`.
async fn answered(
    backend: Backend,
    namespaces: &[&str],
) -> Option<Vec<(Vec<String>, Vec<String>)>> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    let (location, session_id) = seed_target(store).await;
    let scope = (location, "development");
    let moves = vec![
        move_record("move-orders", ("orders", "legacy")),
        move_record("move-customers", ("customers", "legacy")),
        move_record("move-staging-orders", ("orders", "staging")),
    ];
    let steps = vec![
        view_step(
            ("view-orders-required", "move-orders"),
            ("orders", "legacy"),
            "required",
        ),
        view_step(
            ("view-orders-created", "move-orders"),
            ("orders", "legacy"),
            "created",
        ),
        view_step(
            ("view-customers-required", "move-customers"),
            ("customers", "LEGACY"),
            "required",
        ),
        view_step(
            ("view-staging-orders", "move-staging-orders"),
            ("orders", "staging"),
            "required",
        ),
    ];
    ingest_migrations(store, scope, &batch(session_id, "migrations", moves))
        .await
        .expect("moves");
    ingest_old_name_views(store, scope, &batch(session_id, "old_name_views", steps))
        .await
        .expect("steps");
    let mut answers = Vec::new();
    for namespace in namespaces {
        let views = read_compatibility_views(
            store,
            scope,
            &CompatibilityViewsRead {
                session_id,
                generation: 1,
                location: WarehouseStateLocation {
                    database: None,
                    schema: (*namespace).into(),
                },
            },
        )
        .await
        .expect("compatibility views");
        let mut moves: Vec<String> = views.migrations.into_iter().map(|m| m.event_id).collect();
        let mut steps: Vec<String> = views
            .old_name_views
            .into_iter()
            .map(|s| s.event_id)
            .collect();
        moves.sort();
        steps.sort();
        answers.push((moves, steps));
    }
    close_test_store(fixture).await;
    Some(answers)
}

#[test]
fn given_moves_out_of_two_schemas_when_a_catalog_page_asks_for_its_old_name_views_then_only_moves_out_of_that_schema_come_back()
 {
    let owned = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    for backend in [Backend::Sqlite, Backend::Postgres] {
        let Some(answers) = run(answered(backend, &["Legacy", "staging", "main"])) else {
            continue;
        };
        assert_eq!(
            answers,
            vec![
                (
                    owned(&["move-customers", "move-orders"]),
                    owned(&[
                        "view-customers-required",
                        "view-orders-created",
                        "view-orders-required"
                    ]),
                ),
                (
                    owned(&["move-staging-orders"]),
                    owned(&["view-staging-orders"])
                ),
                (Vec::new(), Vec::new()),
            ],
            "{backend:?}: the legacy page gets both of its moves in any letter case, staging only its own, and main, which holds the state tables but no old names, none"
        );
    }
}
