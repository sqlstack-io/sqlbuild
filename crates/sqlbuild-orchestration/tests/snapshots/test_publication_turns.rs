//! A publication stores the bodies the control store lacks in bounded writer turns of their own before one short final turn, so its final turn costs the same however large the project is, and health reports and heartbeats wait at most one chunk behind it.

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::current_snapshot::current_snapshot;
use crate::snapshots::tests::helpers::{project, publication_turns};
use crate::snapshots::tests::test_types::{
    CollectedBodyTestCase, PublicationTurns, PublicationTurnsTestCase,
};
use crate::store_migrations::main::migrate_store::migrate_store;

#[test]
fn given_projects_of_different_sizes_when_they_publish_then_bodies_stage_one_chunk_per_turn_and_the_final_turn_costs_the_same()
 {
    let test_cases = [
        PublicationTurnsTestCase {
            description: "30 models",
            backend: Backend::Sqlite,
            nodes: 30,
            expected_turns: [
                PublicationTurns {
                    staging_turns: 3,
                    largest_staging_turn: 2,
                    final_turn_statements: 16,
                },
                PublicationTurns {
                    staging_turns: 0,
                    largest_staging_turn: 0,
                    final_turn_statements: 15,
                },
            ],
        },
        PublicationTurnsTestCase {
            description: "300 models with several statements of definitions",
            backend: Backend::Sqlite,
            nodes: 300,
            expected_turns: [
                PublicationTurns {
                    staging_turns: 5,
                    largest_staging_turn: 2,
                    final_turn_statements: 16,
                },
                PublicationTurns {
                    staging_turns: 0,
                    largest_staging_turn: 0,
                    final_turn_statements: 15,
                },
            ],
        },
        // PostgreSQL also issues one counted pg_notify batch before each final commit.
        PublicationTurnsTestCase {
            description: "30 models",
            backend: Backend::Postgres,
            nodes: 30,
            expected_turns: [
                PublicationTurns {
                    staging_turns: 3,
                    largest_staging_turn: 2,
                    final_turn_statements: 17,
                },
                PublicationTurns {
                    staging_turns: 0,
                    largest_staging_turn: 0,
                    final_turn_statements: 16,
                },
            ],
        },
        PublicationTurnsTestCase {
            description: "300 models with several statements of definitions",
            backend: Backend::Postgres,
            nodes: 300,
            expected_turns: [
                PublicationTurns {
                    staging_turns: 5,
                    largest_staging_turn: 2,
                    final_turn_statements: 17,
                },
                PublicationTurns {
                    staging_turns: 0,
                    largest_staging_turn: 0,
                    final_turn_statements: 16,
                },
            ],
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
            let mut observed = Vec::new();
            for generation in [1, 2] {
                let input = project(location, test_case.nodes, generation);
                observed.push(publication_turns(store, &input).await);
            }
            assert_eq!(
                observed, test_case.expected_turns,
                "{} on {:?}: staging turns, the largest staging turn and the final turn's statements, first published then republished unchanged",
                test_case.description, test_case.backend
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
        description: "retention collects unreferenced definitions, texts and documents as the final turn begins",
        table: "sqb_snapshots",
        operation: "INSERT",
        condition: "",
        sqlite_body: "DELETE FROM sqb_node_definitions WHERE node_hash NOT IN (SELECT node_hash FROM sqb_snapshot_nodes); \
            DELETE FROM sqb_source_texts WHERE text_hash NOT IN (SELECT text_hash FROM sqb_snapshot_sources); \
            DELETE FROM sqb_documents WHERE document_hash NOT IN (SELECT document_hash FROM sqb_snapshot_documents)",
        postgres_body: "DELETE FROM sqb_node_definitions WHERE node_hash NOT IN (SELECT node_hash FROM sqb_snapshot_nodes); \
            DELETE FROM sqb_source_texts WHERE text_hash NOT IN (SELECT text_hash FROM sqb_snapshot_sources); \
            DELETE FROM sqb_documents WHERE document_hash NOT IN (SELECT document_hash FROM sqb_snapshot_documents)",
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
