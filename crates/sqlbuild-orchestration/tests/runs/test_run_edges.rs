//! A run's lineage is read from the snapshot it was pinned to, and only by a person who may view the whole target.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::role_helpers::{credentials, orders_grant, role_fixture};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::{queue, request, set_deps, snapshot};
use crate::runs::tests::test_types::{EdgeReader, RunEdgesTestCase};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::person::list_person_run_edges::list_person_run_edges;
use dagnet_server::runs::models::RunEdgeRecord;
use dagnet_store::store::errors::ControlError;

#[test]
fn given_a_run_and_a_newer_snapshot_when_its_edges_are_read_then_they_come_from_the_pinned_snapshot()
 {
    let test_cases = [
        RunEdgesTestCase {
            description: "the pinned snapshot's edges, only between the run's own nodes",
            reader: EdgeReader::Administrator,
            run_id: |claimed| claimed,
            expected_edges: Some(&[("customers", "orders"), ("products", "orders")]),
            expected_denied: false,
        },
        RunEdgesTestCase {
            description: "an unknown run is not found",
            reader: EdgeReader::Administrator,
            run_id: |_| Uuid::from_u128(9),
            expected_edges: None,
            expected_denied: false,
        },
        RunEdgesTestCase {
            description: "a person who sees only orders can't read the run's lineage",
            reader: EdgeReader::OrdersMember,
            run_id: |claimed| claimed,
            expected_edges: None,
            expected_denied: true,
        },
    ];
    for backend in [Backend::Sqlite, Backend::Postgres] {
        run(async {
            let Some(fixture) = open_test_store(backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            // Pinned: orders reads customers and products; products reads inventory, which the run leaves out.
            let mut pinned = snapshot(roles.location_id);
            pinned.generation = 2;
            pinned.documents.insert(
                "roles".into(),
                json!({"orders_support": {"description": "Answer order questions",
                    "grants": [orders_grant(json!(["view"]), &["orders"])]}}),
            );
            set_deps(&mut pinned, "orders", &["customers", "products"]);
            set_deps(&mut pinned, "products", &["inventory"]);
            let published = publish_snapshot(store, &pinned).await.expect("publish");
            queue(
                store,
                &request(
                    (roles.location_id, published.snapshot_id),
                    1,
                    1,
                    &["customers", "orders", "products"],
                ),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("queued run");
            // A newer snapshot in which orders reads only products.
            let mut newer = pinned.clone();
            newer.generation = 3;
            set_deps(&mut newer, "orders", &["products"]);
            publish_snapshot(store, &newer)
                .await
                .expect("publish newer");

            let readers = [
                credentials(&roles.administrator),
                credentials(&roles.member),
            ];
            let edges = |pairs: &[(&str, &str)]| {
                pairs
                    .iter()
                    .map(|(from, to)| RunEdgeRecord {
                        from: (*from).into(),
                        to: (*to).into(),
                    })
                    .collect::<Vec<_>>()
            };
            for test_case in &test_cases {
                let read = list_person_run_edges::<Action, SqlRunHost>(
                    store,
                    (&roles.context, readers[test_case.reader as usize]),
                    (
                        roles.location_id,
                        "development",
                        (test_case.run_id)(claim.request.run_id),
                    ),
                    DefaultRole::None,
                )
                .await;
                assert_eq!(
                    matches!(read, Err(ControlError::Denied { .. })),
                    test_case.expected_denied,
                    "{backend:?}: {}: {read:?}",
                    test_case.description
                );
                assert_eq!(
                    read.ok().flatten(),
                    test_case.expected_edges.map(edges),
                    "{backend:?}: {}",
                    test_case.description
                );
            }
            close_test_store(fixture).await;
        });
    }
}
