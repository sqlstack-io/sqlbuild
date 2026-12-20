//! Snapshot bodies are read as hexadecimal text, whole snapshots are decoded once and shared while they fit the cache, a publication is decoded before its first read, and decoding waits for the memory budget.

use serde_json::json;

use crate::control_store::tests::store_helpers::{in_own_process, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::snapshots::constants::DEFAULT_SNAPSHOT_CACHE_BYTES;
use crate::snapshots::tests::helpers::{
    budgeted_read, cached_snapshot_reads, needed_functions_on_snapshot, warmed_reads,
    whole_snapshot_reads,
};
use crate::snapshots::tests::test_types::{
    DecodeBudgetTestCase, NeededFunctionsTestCase, SnapshotCacheTestCase, StoredBodyTestCase,
    WarmedSnapshotTestCase, WholeSnapshotReadTestCase, WholeSnapshotReads,
};
use dagnet_store::store::main::compress::compress;
use dagnet_store::store::main::decompress::decompress;

/// Every function in `function_snapshot`, so a selection may gain any of them.
const EVERY_FUNCTION: &[&str] = &[
    "table_fn:customer_lookup",
    "udf:order_bonus",
    "udf:order_double",
    "udf:order_round",
];

#[test]
fn given_a_published_snapshot_when_each_reader_reads_it_then_every_body_arrives_as_hex_and_one_copy_is_shared()
 {
    let expected = WholeSnapshotReads {
        current_nodes: 2,
        current_sources: 2,
        current_documents: 1,
        shared_nodes: 2,
        selected_nodes: 1,
        one_shared_copy: true,
    };
    let test_cases = [
        WholeSnapshotReadTestCase {
            description: "SQLite snapshot readers",
            backend: Backend::Sqlite,
            expected_reads: WholeSnapshotReads { ..expected },
        },
        WholeSnapshotReadTestCase {
            description: "PostgreSQL snapshot readers",
            backend: Backend::Postgres,
            expected_reads: expected,
        },
    ];
    for test_case in test_cases {
        let Some(observed) = run(whole_snapshot_reads(test_case.backend)) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_reads,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_stored_body_when_it_is_decoded_then_only_hexadecimal_text_is_accepted() {
    let hex: String = compress(b"orders")
        .expect("compress")
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let bytes: Vec<u8> = compress(b"orders").expect("compress");
    let test_cases = [
        StoredBodyTestCase {
            description: "a body selected as hexadecimal text decodes",
            stored: json!(hex),
            expected_decoded: Ok(b"orders"),
        },
        StoredBodyTestCase {
            description: "a body selected as bytes, one JSON number per byte, is refused",
            stored: json!(bytes),
            expected_decoded: Err(
                "invalid control-plane data: a stored body must be selected as hexadecimal text, not bytes",
            ),
        },
    ];
    for test_case in test_cases {
        let observed = decompress(&test_case.stored).map_err(|error| error.to_string());
        assert_eq!(
            observed.as_deref().map_err(String::as_str),
            test_case.expected_decoded,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_publication_when_it_is_first_read_then_it_is_already_decoded_and_current_snapshot_needs_no_decode_budget()
 {
    let test_cases = [WarmedSnapshotTestCase {
        description: "a publication measured alone, so no other test evicts it from the shared cache",
        backend: Backend::Postgres,
        expected_reads: (true, true),
    }];
    for test_case in test_cases {
        let Some(observed) = in_own_process(
            concat!(
                module_path!(),
                "::given_a_publication_when_it_is_first_read_then_it_is_already_decoded_and_current_snapshot_needs_no_decode_budget"
            ),
            || run(warmed_reads(test_case.backend)),
        ) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_reads,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_spent_decode_budget_when_a_whole_snapshot_read_starts_then_it_waits_until_the_budget_frees()
 {
    let test_cases = [
        DecodeBudgetTestCase {
            description: "SQLite whole-snapshot read",
            backend: Backend::Sqlite,
            expected_wait: (false, 2),
        },
        DecodeBudgetTestCase {
            description: "PostgreSQL whole-snapshot read",
            backend: Backend::Postgres,
            expected_wait: (false, 2),
        },
    ];
    for test_case in test_cases {
        let Some(observed) = run(budgeted_read(test_case.backend)) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_wait,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_narrowed_selection_when_its_functions_are_found_then_only_the_functions_its_nodes_call_are_added()
 {
    let test_cases = [
        NeededFunctionsTestCase {
            description: "a model gains no function a model it reads calls, nor one its source's loader reads",
            selection: &["model:orders"],
            allowed: EVERY_FUNCTION,
            expected_needed: &["model:orders"],
        },
        NeededFunctionsTestCase {
            description: "models gain each function they call, with the functions those call",
            selection: &["model:customers", "model:stg_orders"],
            allowed: EVERY_FUNCTION,
            expected_needed: &[
                "model:customers",
                "model:stg_orders",
                "table_fn:customer_lookup",
                "udf:order_double",
                "udf:order_round",
            ],
        },
        NeededFunctionsTestCase {
            description: "a model gains no function its run did not write, but still the ones that function calls",
            selection: &["model:stg_orders"],
            allowed: &["udf:order_round"],
            expected_needed: &["model:stg_orders", "udf:order_round"],
        },
        NeededFunctionsTestCase {
            description: "a Python asset gains nothing from the models it reads",
            selection: &["asset:export_orders"],
            allowed: EVERY_FUNCTION,
            expected_needed: &["asset:export_orders"],
        },
        NeededFunctionsTestCase {
            description: "a load gains nothing through the Python node it depends on",
            selection: &["load:raw_exports"],
            allowed: EVERY_FUNCTION,
            expected_needed: &["load:raw_exports"],
        },
    ];
    for backend in [Backend::Sqlite, Backend::Postgres] {
        for test_case in &test_cases {
            let Some(observed) = run(needed_functions_on_snapshot(
                backend,
                (test_case.selection, test_case.allowed),
            )) else {
                continue;
            };
            assert_eq!(
                observed, test_case.expected_needed,
                "{backend:?}: {}",
                test_case.description
            );
        }
    }
}

#[test]
fn given_three_targets_and_a_development_snapshot_when_read_in_turn_then_each_stays_decoded_while_the_cache_has_room()
 {
    let test_cases = [
        SnapshotCacheTestCase {
            description: "SQLite, the server's shared cache",
            backend: Backend::Sqlite,
            capacity: None,
            expected_reads: ([true, true, true], None),
        },
        SnapshotCacheTestCase {
            description: "PostgreSQL, the server's shared cache",
            backend: Backend::Postgres,
            capacity: None,
            expected_reads: ([true, true, true], None),
        },
        SnapshotCacheTestCase {
            description: "a cache of the default size counts three decodes and three hits",
            backend: Backend::Sqlite,
            capacity: Some(DEFAULT_SNAPSHOT_CACHE_BYTES),
            expected_reads: (
                [true, true, true],
                Some((
                    "snapshot_cache hits=3 misses=3 evictions=0 held_snapshots=3",
                    true,
                )),
            ),
        },
        SnapshotCacheTestCase {
            description: "a cache with no room still keeps the two most recently read snapshots",
            backend: Backend::Sqlite,
            capacity: Some(1),
            expected_reads: (
                [false, false, false],
                Some((
                    "snapshot_cache hits=0 misses=6 evictions=4 held_snapshots=2",
                    true,
                )),
            ),
        },
    ];
    for test_case in test_cases {
        let Some((decoded, summary)) =
            run(cached_snapshot_reads(test_case.backend, test_case.capacity))
        else {
            continue;
        };
        assert_eq!(
            (
                decoded,
                summary
                    .as_ref()
                    .map(|(line, empty)| (line.as_str(), *empty))
            ),
            test_case.expected_reads,
            "{}",
            test_case.description
        );
    }
}
