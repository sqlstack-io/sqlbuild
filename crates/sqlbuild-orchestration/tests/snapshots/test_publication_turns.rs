//! A publication stores the bodies the control store lacks in bounded writer turns of their own before one short final turn, so its final turn costs the same however large the project is, and health reports and heartbeats wait at most one chunk behind it.

use std::time::Duration;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::schema::helpers::{execute, query_items};
use crate::control_store::tests::store_helpers::{
    close_test_store, in_own_process, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::current_snapshot::current_snapshot;
use crate::snapshots::tests::helpers::{
    alternating_large_publications, project, publication_turns,
};
use crate::snapshots::tests::test_types::{
    CollectedBodyTestCase, LargePublicationTestCase, PublicationTurns, PublicationTurnsTestCase,
    SourceLinksTestCase,
};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_store::store::constants::WRITER_HOLD_BUDGET;

#[test]
fn given_shared_sources_when_legacy_writers_replace_links_then_every_node_reads_its_own_sql() {
    let test_cases = [
        SourceLinksTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_links: 4,
        },
        SourceLinksTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_links: 4,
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
            input.nodes.get_mut("orders").expect("orders").compiled_sql =
                Some("select 2 as id".into());
            publish_snapshot(store, &input).await.expect("publish");
            let links = query_items(store, "SELECT node_key AS item FROM sqb_source_links").await;
            assert_eq!(
                links.len(),
                test_case.expected_links,
                "{}",
                test_case.description
            );
            let current = current_snapshot(store, location, &input.target)
                .await
                .expect("read")
                .expect("snapshot");
            assert_eq!(current.nodes, input.nodes);

            // The previous server deletes by snapshot and publishes one set of links per node.
            execute(
                store,
                "CREATE TABLE saved_links AS SELECT * FROM sqb_snapshot_sources; \
                DELETE FROM sqb_snapshot_sources; UPDATE sqb_snapshot_nodes SET source_owner=NULL; \
                INSERT INTO sqb_snapshot_sources (snapshot_id, node_key, kind, text_hash) \
                SELECT snapshot_id, node_key, kind, text_hash FROM saved_links",
            )
            .await;
            let current = current_snapshot(store, location, &input.target)
                .await
                .expect("legacy read")
                .expect("snapshot");
            assert_eq!(current.nodes, input.nodes);
            close_test_store(fixture).await;
        });
    }
}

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
                    final_turn_statements: 15,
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
                    final_turn_statements: 15,
                },
                PublicationTurns {
                    staging_turns: 0,
                    largest_staging_turn: 0,
                    final_turn_statements: 15,
                },
            ],
        },
        // PostgreSQL reads the clock with the staging lock and sends pg_notify at final commit.
        PublicationTurnsTestCase {
            description: "30 models",
            backend: Backend::Postgres,
            nodes: 30,
            expected_turns: [
                PublicationTurns {
                    staging_turns: 3,
                    largest_staging_turn: 1,
                    final_turn_statements: 16,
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
                    largest_staging_turn: 1,
                    final_turn_statements: 16,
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
fn given_ten_thousand_nodes_when_first_published_then_the_writer_stays_within_budget() {
    let test_cases = [LargePublicationTestCase {
        description: "SQLite and PostgreSQL first generations, alternating which publishes first",
        rounds: 4,
        backends: [Backend::Sqlite, Backend::Postgres],
        expected_final_turn_statements: [13, 14],
    }];
    for test_case in test_cases {
        let Some(samples) = in_own_process(
            concat!(
                module_path!(),
                "::given_ten_thousand_nodes_when_first_published_then_the_writer_stays_within_budget"
            ),
            || alternating_large_publications(test_case.backends, test_case.rounds),
        ) else {
            continue;
        };
        for (index, samples) in samples.iter().enumerate() {
            let backend: Backend = test_case.backends[index];
            let mut held: Vec<Duration> = samples
                .iter()
                .map(|sample| sample.held.unwrap_or(Duration::MAX))
                .collect();
            held.sort();
            let cpu: Vec<Option<Duration>> = samples.iter().map(|sample| sample.cpu).collect();
            let completed: Vec<usize> = samples
                .iter()
                .filter(|sample| sample.held.is_some())
                .map(|sample| sample.final_turn_statements)
                .collect();
            let shown: Vec<String> = samples
                .iter()
                .map(|sample| {
                    sample
                        .held
                        .map_or("stopped at the limit".to_owned(), |held| {
                            format!("{held:?}")
                        })
                })
                .collect();
            assert!(
                held[held.len() / 2] <= WRITER_HOLD_BUDGET,
                "{}: {backend:?} writer held for {shown:?}",
                test_case.description
            );
            assert!(
                cpu.iter()
                    .all(|used| used.is_some_and(|used| used <= WRITER_HOLD_BUDGET)),
                "{}: {backend:?} CPU time while holding the writer: {cpu:?}",
                test_case.description
            );
            assert_eq!(
                completed,
                vec![test_case.expected_final_turn_statements[index]; completed.len()],
                "{}: {backend:?} final writer statements",
                test_case.description
            );
        }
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
