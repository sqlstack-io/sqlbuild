//! A reconciling location sends only the state-table records its server lacks, names the ones the table lost, and keeps its change tokens on the server, so a restarted location still skips unchanged tables; a server older than the location stops the sync.

use serde_json::{Value, json};
use sqlbuild_orchestration::warehouse_metadata::constants::MAX_HISTORY_PAGE_RECORDS;
use sqlbuild_orchestration::warehouse_metadata::main::reconcile::record_hash::page_record_hash;
use sqlbuild_orchestration::warehouse_metadata::models::WarehouseHistoryKind;

use crate::native_commands::tests::helpers::{
    current_control, older_control, reconciling_sync, state_event,
};
use crate::native_commands::tests::test_types::{
    FakeControl, HashReconcileTestCase, ScanTokenTestCase,
};

#[test]
fn given_a_mirrored_state_table_when_a_location_reconciles_it_then_only_changed_records_travel() {
    let test_cases = [
        HashReconcileTestCase {
            description: "10 of 30,000 rows replaced: 10 sent on the first page, 10 removed",
            rows: 30_000,
            replaced: 10,
            expected_outcome: (10, 2, 10, true, Some("after-change".into())),
        },
        HashReconcileTestCase {
            description: "nothing replaced: only the last page is posted, and nothing is removed",
            rows: 30_000,
            replaced: 0,
            expected_outcome: (0, 1, 0, true, Some("after-change".into())),
        },
        HashReconcileTestCase {
            description: "2,500 replaced across two pages: removals go in chunks the server accepts",
            rows: 30_000,
            replaced: 2_500,
            expected_outcome: (2_500, 3, 2_500, true, Some("after-change".into())),
        },
    ];
    for test_case in test_cases {
        let event = |index: usize| state_event(&format!("event-{index:05}"));
        let mut held: Vec<String> = (0..test_case.rows)
            .map(|index| {
                page_record_hash(WarehouseHistoryKind::JanitorEvents, &event(index)).expect("hash")
            })
            .collect();
        held.sort();
        let table: Vec<Value> = (0..test_case.replaced)
            .map(|index| state_event(&format!("fresh-{index:05}")))
            .chain((test_case.replaced..test_case.rows).map(event))
            .collect();
        let chunks: Vec<&[Value]> = table.chunks(MAX_HISTORY_PAGE_RECORDS).collect();
        let pages: Vec<Value> = chunks
            .iter()
            .enumerate()
            .map(|(index, records)| {
                json!({
                    "records": records,
                    "next_after": (index + 1 < chunks.len()).then(|| [records[records.len() - 1]["event_id"].clone()]),
                    "change_token": (index == 0).then_some("after-change"),
                })
            })
            .collect();
        let (_, requests, _) = reconciling_sync(
            (
                current_control,
                FakeControl {
                    held,
                    tokens: json!([]),
                    requests: Vec::new(),
                    page_answers: Vec::new(),
                },
            ),
            (&pages, pages.len()),
        );
        let posted: Vec<&Value> = requests
            .iter()
            .filter(|(path, _)| path.ends_with("/metadata"))
            .map(|(_, body)| body)
            .collect();
        let removed: usize = requests
            .iter()
            .filter(|(path, _)| path.ends_with("/record-removal"))
            .map(|(_, body)| body["hashes"].as_array().map_or(0, Vec::len))
            .sum();
        let scans: std::collections::BTreeSet<&str> = posted
            .iter()
            .map(|body| &body["scan"]["scan_id"])
            .chain(
                requests
                    .iter()
                    .filter(|(path, _)| path.ends_with("/record-removal"))
                    .map(|(_, body)| &body["scan_id"]),
            )
            .filter_map(Value::as_str)
            .collect();
        let one_incomplete_scan: bool = scans.len() == 1
            && posted
                .iter()
                .all(|body| body["scan"]["complete"] == json!(false));
        let kept: Option<String> = requests
            .iter()
            .filter(|(path, _)| path.ends_with("/scan-token"))
            .find_map(|(_, body)| body["recorded"]["token"].as_str().map(str::to_owned));
        assert_eq!(
            (
                posted
                    .iter()
                    .map(|body| body["records"].as_array().map_or(0, Vec::len))
                    .sum::<usize>(),
                posted.len(),
                removed,
                one_incomplete_scan,
                kept,
            ),
            test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_restarted_location_when_it_syncs_then_it_skips_on_the_tokens_its_server_keeps_and_an_older_server_stops_it()
 {
    let kept = json!([{
        "location": {"database": "analytics", "schema": "state"},
        "kind": "janitor_events",
        "recorded": {"token": "kept-token", "reconciled": true, "delivered": true, "mirrored": 30000},
    }]);
    let test_cases = [
        ScanTokenTestCase {
            description: "a kept token lets the first read skip the unchanged table",
            server: current_control,
            tokens: kept.clone(),
            page: json!({"records": [], "next_after": null, "unchanged": true}),
            expected_outcome: (Some("kept-token".into()), false, 0),
        },
        ScanTokenTestCase {
            description: "without a kept token the table is read and reconciled",
            server: current_control,
            tokens: json!([]),
            page: json!({"records": [], "next_after": null}),
            expected_outcome: (None, false, 1),
        },
        ScanTokenTestCase {
            description: "a server older than the location stops the sync before any read",
            server: older_control,
            tokens: kept,
            page: json!({"records": [], "next_after": null}),
            expected_outcome: (None, true, 0),
        },
    ];
    for test_case in test_cases {
        let (state, requests, reads) = reconciling_sync(
            (
                test_case.server,
                FakeControl {
                    held: Vec::new(),
                    tokens: test_case.tokens,
                    requests: Vec::new(),
                    page_answers: Vec::new(),
                },
            ),
            (&[test_case.page], 1),
        );
        assert_eq!(
            (
                reads
                    .first()
                    .and_then(|read| read["janitor_events"]["unchanged_token"].as_str())
                    .map(str::to_owned),
                state.halted,
                requests
                    .iter()
                    .filter(|(path, _)| path.ends_with("/metadata"))
                    .count(),
            ),
            test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}
