//! A history page of any kind takes one writer turn and issues the same store statements whether it carries 50 records or a full page, so a busy writer delays it once, never once per chunk.

use crate::control_store::tests::store_helpers::{in_own_process, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::warehouse_metadata::main::ingest::ingest_audit_results::ingest_audit_results;
use crate::warehouse_metadata::main::ingest::ingest_catalog::ingest_catalog;
use crate::warehouse_metadata::main::ingest::ingest_fingerprints::ingest_fingerprints;
use crate::warehouse_metadata::main::ingest::ingest_node_results::ingest_node_results;
use crate::warehouse_metadata::main::ingest::ingest_resource_costs::ingest_resource_costs;
use crate::warehouse_metadata::main::ingest::ingest_source_freshness::ingest_source_freshness;
use crate::warehouse_metadata::main::ingest::ingest_statistics::ingest_statistics;
use crate::warehouse_metadata::tests::helpers::{
    catalog_record, freshness_record, history_record, main_schema_scan, no_scan, page_costs,
};
use crate::warehouse_metadata::tests::test_types::{IngestPageCostTestCase, PageCost};
use dagnet_store::store::constants::WRITER_HOLD_BUDGET;

#[test]
fn given_a_history_page_of_50_records_or_a_full_page_when_it_is_ingested_then_it_takes_one_writer_turn_and_the_same_statements()
 {
    let test_cases = [
        IngestPageCostTestCase {
            description: "fingerprints, with their definition texts",
            kind: "fingerprints",
            record: || history_record("fingerprint_lookup.json"),
            distinct: "event_id",
            ingest: |store, scope, page| Box::pin(ingest_fingerprints(store, scope, page)),
            sizes: (50, 2000),
            scan: no_scan,
            expected_turns_and_same_statements: (1, 1, true),
        },
        IngestPageCostTestCase {
            description: "source freshness",
            kind: "source_freshness",
            record: freshness_record,
            distinct: "event_id",
            ingest: |store, scope, page| Box::pin(ingest_source_freshness(store, scope, page)),
            sizes: (50, 2000),
            scan: no_scan,
            expected_turns_and_same_statements: (1, 1, true),
        },
        IngestPageCostTestCase {
            description: "audit results, a state history with text filter columns",
            kind: "audit_results",
            record: || history_record("audit_result_history.json"),
            distinct: "result_id",
            ingest: |store, scope, page| Box::pin(ingest_audit_results(store, scope, page)),
            sizes: (50, 2000),
            scan: no_scan,
            expected_turns_and_same_statements: (1, 1, true),
        },
        IngestPageCostTestCase {
            description: "node results, a state history without filter columns",
            kind: "node_results",
            record: || history_record("node_result_history.json"),
            distinct: "node_name",
            ingest: |store, scope, page| Box::pin(ingest_node_results(store, scope, page)),
            sizes: (50, 2000),
            scan: no_scan,
            expected_turns_and_same_statements: (1, 1, true),
        },
        IngestPageCostTestCase {
            description: "resource costs, a state history with number and time filter columns",
            kind: "resource_costs",
            record: || history_record("resource_cost_history.json"),
            distinct: "observation_id",
            ingest: |store, scope, page| Box::pin(ingest_resource_costs(store, scope, page)),
            sizes: (50, 2000),
            scan: no_scan,
            expected_turns_and_same_statements: (1, 1, true),
        },
        IngestPageCostTestCase {
            description: "a catalog scan",
            kind: "catalog",
            record: catalog_record,
            distinct: "name",
            ingest: |store, scope, page| Box::pin(ingest_catalog(store, scope, page)),
            sizes: (50, 2000),
            scan: main_schema_scan,
            expected_turns_and_same_statements: (1, 1, true),
        },
        IngestPageCostTestCase {
            description: "statistics, at most 100 relations a page",
            kind: "statistics",
            record: || history_record("warehouse_statistics.json"),
            distinct: "name",
            ingest: |store, scope, page| Box::pin(ingest_statistics(store, scope, page)),
            sizes: (10, 100),
            scan: no_scan,
            expected_turns_and_same_statements: (1, 1, true),
        },
    ];
    let backends = [Backend::Sqlite, Backend::Postgres];
    // The hold is bounded by the CPU time this process used while holding the writer, which a busy machine doesn't stretch as it stretches wall time. On PostgreSQL that leaves out the server's own time; the turn and statement counts still cover it. Only this test may run in the process that measures it, as other tests' CPU time would count too.
    let measured: Vec<Option<(PageCost, PageCost)>> = in_own_process(
        concat!(
            module_path!(),
            "::given_a_history_page_of_50_records_or_a_full_page_when_it_is_ingested_then_it_takes_one_writer_turn_and_the_same_statements"
        ),
        || {
            Some(
                backends
                    .iter()
                    .flat_map(|&backend| {
                        test_cases
                            .iter()
                            .map(move |test_case| run(page_costs(backend, test_case)))
                    })
                    .collect(),
            )
        },
    )
    .expect("the page cost test needs PostgreSQL");
    let mut measured = measured.into_iter();
    for backend in backends {
        for test_case in &test_cases {
            let (small, full) = measured
                .next()
                .expect("one measurement per case")
                .expect("both backends");
            assert_eq!(
                (small.turns, full.turns, small.statements == full.statements),
                test_case.expected_turns_and_same_statements,
                "{backend:?} {}: {} statements for {} records, {} for {}",
                test_case.description,
                small.statements,
                test_case.sizes.0,
                full.statements,
                test_case.sizes.1
            );
            assert!(
                full.hold_cpu.is_some_and(|cpu| cpu <= WRITER_HOLD_BUDGET),
                "{backend:?} {}: a full page used {:?} of CPU time holding the writer, for {:?}",
                test_case.description,
                full.hold_cpu,
                full.hold
            );
        }
    }
}
