//! A publication stores the bodies the control store lacks in bounded writer turns of their own before one short final turn, so its final turn costs the same however large the project is, and health reports and heartbeats wait at most one chunk behind it.

use std::cell::{Cell, RefCell};

use serde_json::json;
use sqlbuild_recall::records::main::sha256_hex::sha256_hex;

use super::helpers::snapshot;
use super::test_types::{CollectedBodyTestCase, PublicationTurns, PublicationTurnsTestCase};
use crate::credentials::tests::location_helpers::create_location;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::current_snapshot::current_snapshot;
use crate::snapshots::models::{SnapshotInput, SnapshotNode};
use crate::store::_helpers::statement_count::{STATEMENTS, TURNS};
use crate::store::main::migrate_store::migrate_store;
use crate::store::models::{ControlStore, TransactionMode};
use crate::store::tests::fault_helpers::{install_fault, remove_fault};
use crate::store::tests::fault_types::TransactionFault;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

/// Hash text per node, which compresses about as poorly as real documentation: enough over 300 nodes that their definitions take several statements.
const NODE_TEXT_HASHES: usize = 400;

#[test]
fn given_projects_of_different_sizes_when_they_publish_then_bodies_stage_one_chunk_per_turn_and_the_final_turn_costs_the_same()
 {
    let unchanged = |final_turn_statements| PublicationTurns {
        staging_turns: 0,
        largest_staging_turn: 0,
        final_turn_statements,
    };
    let mut test_cases = Vec::new();
    for backend in [Backend::Sqlite, Backend::Postgres] {
        test_cases.push(PublicationTurnsTestCase {
            description: "30 models",
            backend,
            nodes: 30,
            expected_turns: [
                PublicationTurns {
                    staging_turns: 3,
                    largest_staging_turn: 2,
                    final_turn_statements: 16,
                },
                unchanged(15),
            ],
        });
        test_cases.push(PublicationTurnsTestCase {
            description: "300 models with several statements of definitions",
            backend,
            nodes: 300,
            expected_turns: [
                PublicationTurns {
                    staging_turns: 5,
                    largest_staging_turn: 2,
                    final_turn_statements: 16,
                },
                unchanged(15),
            ],
        });
    }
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
            let mut observed = Vec::new();
            for generation in [1, 2] {
                let input = project(location, test_case.nodes, generation);
                observed.push(publication_turns(store, &input).await);
            }
            assert_eq!(
                observed,
                test_case.expected_turns,
                "{} on {:?}: staging turns, the largest staging turn and the final turn's statements, first published then republished unchanged",
                test_case.description,
                test_case.backend
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_staged_bodies_collected_before_the_final_turn_when_the_snapshot_publishes_then_it_reads_back_whole()
 {
    let test_cases = [
        CollectedBodyTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_whole: true,
        },
        CollectedBodyTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_whole: true,
        },
    ];
    let collect = TransactionFault {
        description: "retention collects unreferenced bodies as the final turn begins",
        table: "sqb_snapshots",
        operation: "INSERT",
        condition: "",
        sqlite_body: "DELETE FROM sqb_node_definitions WHERE node_hash NOT IN (SELECT node_hash FROM sqb_snapshot_nodes); \
            DELETE FROM sqb_source_texts WHERE text_hash NOT IN (SELECT text_hash FROM sqb_snapshot_sources)",
        postgres_body: "DELETE FROM sqb_node_definitions WHERE node_hash NOT IN (SELECT node_hash FROM sqb_snapshot_nodes); \
            DELETE FROM sqb_source_texts WHERE text_hash NOT IN (SELECT text_hash FROM sqb_snapshot_sources)",
    };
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
            let input = project(location, 3, 1);
            install_fault(store, &collect).await;
            let published = publish_snapshot(store, &input).await;
            remove_fault(store, &collect).await;
            published.expect("publish");
            let current = current_snapshot(store, location, &input.target)
                .await
                .expect("read")
                .expect("current snapshot");
            assert_eq!(
                current.nodes == input.nodes,
                test_case.expected_whole,
                "{}: a snapshot whose staged bodies were collected before its final turn reads back whole",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

/// `nodes` models with SQL and hash-text descriptions that depend only on their names, so every generation republishes the same content.
fn project(location: uuid::Uuid, nodes: usize, generation: i64) -> SnapshotInput {
    let mut input = snapshot(location);
    input.generation = generation;
    for index in 0..nodes {
        let name = format!("orders_{index:04}");
        let description: String = (0..NODE_TEXT_HASHES)
            .map(|piece| sha256_hex(format!("{name}/{piece}").as_bytes()))
            .collect();
        let sql = format!("select order_id from main.orders_{index:04}");
        input.nodes.insert(
            format!("model:{name}"),
            SnapshotNode {
                kind: "model".into(),
                definition: json!({"name": name, "description": description}),
                raw_sql: Some(sql.clone()),
                compiled_sql: Some(sql),
                python_source: None,
            },
        );
    }
    input
}

/// The writer turns publishing `input` took.
async fn publication_turns(store: &ControlStore, input: &SnapshotInput) -> PublicationTurns {
    let turns = STATEMENTS
        .scope(
            Cell::new(0),
            TURNS.scope(RefCell::new(Vec::new()), async {
                publish_snapshot(store, input).await.expect("publish");
                TURNS.with(RefCell::take)
            }),
        )
        .await;
    let staging: Vec<usize> = turns
        .iter()
        .filter(|(mode, _)| *mode == TransactionMode::Write)
        .map(|(_, statements)| *statements)
        .collect();
    PublicationTurns {
        staging_turns: staging.len(),
        largest_staging_turn: staging.into_iter().max().unwrap_or_default(),
        final_turn_statements: turns
            .iter()
            .filter(|(mode, _)| *mode == TransactionMode::Publish)
            .map(|(_, statements)| *statements)
            .sum(),
    }
}
