//! A node printing about 1 GB leaves the control store holding only its small index.

use std::time::Instant;

use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::run_output::tests::helpers::{
    batch, batch_statements, claimed_run, output_store, page_query, reader, segment,
};
use crate::run_output::tests::test_types::{
    OutputBatchStatementsTestCase, OutputLargeTestCase, PageStart,
};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::run_output::constants::BATCH_TEXT_BYTES;
use dagnet_server::run_output::main::publish_output_batch::publish_output_batch;
use dagnet_server::run_output::main::read_person_output_page::read_person_output_page;
use dagnet_server::run_output::models::OutputStream;

#[test]
fn given_a_node_printing_a_gigabyte_when_it_is_stored_then_the_control_store_holds_only_the_index()
{
    let test_cases = [OutputLargeTestCase {
        description: "about 1 GB of stdout from one node on SQLite",
        backend: Backend::Sqlite,
        printed_bytes: 1 << 30,
        expected_control_bytes_below: 16 * 1024 * 1024,
        expected_tail_lines: 2,
    }];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let folder = tempfile::tempdir().expect("output folder");
            let output = output_store(store, folder.path(), None);
            let (location, claim) = claimed_run(store).await;
            let line = "2026-11-21T10:00:00Z model orders processed partition 000123 rows=48210 status=ok\n";
            let text: String = line.repeat(BATCH_TEXT_BYTES / line.len());
            let batches: usize = test_case.printed_bytes.div_ceil(text.len());
            let started = Instant::now();
            for number in 0..batches {
                publish_output_batch::<crate::api::models::ServerFacts>(
                    store,
                    &output,
                    (claim.request.run_id, claim.claim_id),
                    batch(
                        number as u64,
                        vec![segment(Some("model:orders"), OutputStream::Stdout, &text)],
                    ),
                )
                .await
                .expect("batch");
            }
            let directory = fixture.directory.as_ref().expect("SQLite folder");
            let control_bytes: u64 = std::fs::read_dir(directory.path())
                .expect("control folder")
                .flatten()
                .map(|entry| {
                    entry
                        .metadata()
                        .map(|metadata| metadata.len())
                        .unwrap_or_default()
                })
                .sum();
            assert!(
                control_bytes < test_case.expected_control_bytes_below,
                "{}: the control store holds {control_bytes} bytes after {batches} batches in {:?}",
                test_case.description,
                started.elapsed()
            );
            let lines_per_batch = (text.len() / line.len()) as i64;
            let (context, admin) = reader(store).await;
            let page = read_person_output_page::<crate::authorization::models::Action>(
                store,
                &output,
                (
                    (&context, admin),
                    (location, "development", claim.request.run_id),
                    DefaultRole::None,
                ),
                &page_query(
                    (Some("model:orders"), Some(OutputStream::Stdout)),
                    PageStart {
                        tail: true,
                        ..PageStart::default()
                    },
                    (2, false, None),
                ),
            )
            .await
            .expect("tail")
            .expect("run");
            assert_eq!(
                (page.line_count, page.rows.len()),
                (
                    lines_per_batch * batches as i64,
                    test_case.expected_tail_lines
                ),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_output_batches_when_they_are_stored_then_their_statements_do_not_grow_with_them_and_each_node_s_lines_and_marks_number_in_order()
 {
    let test_cases = [
        OutputBatchStatementsTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            segments: &[10, 100],
            error_lines: 1,
            expected_first_node: (vec![1, 3, 4], (3, 2, 5), (4, 2)),
        },
        OutputBatchStatementsTestCase {
            description: "SQLite, with a stream's marks capped partway through a batch",
            backend: Backend::Sqlite,
            segments: &[2],
            error_lines: 6_000,
            expected_first_node: (vec![1, 6_002, 6_003], (10_001, 2, 10_003), (12_002, 10_000)),
        },
        OutputBatchStatementsTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            segments: &[10, 100],
            error_lines: 1,
            expected_first_node: (vec![1, 3, 4], (3, 2, 5), (4, 2)),
        },
        OutputBatchStatementsTestCase {
            description: "PostgreSQL, with a stream's marks capped partway through a batch",
            backend: Backend::Postgres,
            segments: &[2],
            error_lines: 6_000,
            expected_first_node: (vec![1, 6_002, 6_003], (10_001, 2, 10_003), (12_002, 10_000)),
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let measured = run(async {
            let mut measured = Vec::new();
            for segments in test_case.segments {
                let fixture = open_test_store(test_case.backend)
                    .await
                    .expect("required backend");
                let folder = tempfile::tempdir().expect("output folder");
                let output = output_store(&fixture.store, folder.path(), None);
                measured.push(
                    batch_statements(&fixture.store, &output, (*segments, test_case.error_lines))
                        .await,
                );
                close_test_store(fixture).await;
            }
            measured
        });
        for (statements, first_node) in &measured {
            assert_eq!(
                statements, &measured[0].0,
                "{}: a batch of {:?} segments takes the same statements whatever its size",
                test_case.description, test_case.segments
            );
            assert_eq!(
                first_node, &test_case.expected_first_node,
                "{}: a node's segments in one batch number its lines after each other across streams, and each stream keeps its first marks",
                test_case.description
            );
        }
        completed += 1;
    }
    assert_eq!(completed, 4, "every case runs on both backends");
}
