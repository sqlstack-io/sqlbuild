//! A run row the store can't read is named by a marker in its listing window; the rows beside it still list and page, and a queued one fails on its own instead of stopping admission.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::runs::constants::RUN_TERMINATED_EVENT;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::models::RunReasonCode;
use crate::runs::tests::helpers::{
    json_column, listed, request, request_runs, rows, run_numbers, snapshot,
};
use crate::runs::tests::test_types::{
    UnaddressableQueuedRunTestCase, UnreadableQueuedRunTestCase, UnreadableRunTestCase,
};
use crate::runs::types::RunsListing;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::migrate_store::migrate_store;
use crate::store::main::query::query;
use crate::store::models::{Parameter, TransactionMode};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_one_unreadable_run_row_among_good_ones_when_listed_then_the_good_runs_list_and_a_marker_names_it()
 {
    let test_cases = [
        UnreadableRunTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_newest: (vec![4, 2, 1], vec![3]),
            expected_window_of_two: (vec![4], vec![3]),
            expected_queue: (vec![1, 2, 4], Vec::new()),
            expected_after_marker: vec![2],
            expected_error: "missing field `kind`",
        },
        UnreadableRunTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_newest: (vec![4, 2, 1], vec![3]),
            expected_window_of_two: (vec![4], vec![3]),
            expected_queue: (vec![1, 2, 4], Vec::new()),
            expected_after_marker: vec![2],
            expected_error: "missing field `kind`",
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let requests: Vec<_> = (1..=4)
                .map(|id| request((location, published.snapshot_id), id, 1, &["orders"]))
                .collect();
            request_runs(store, &requests).await;
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET request_json='{}', status='success' WHERE run_id=$1",
                vec![Parameter::Id(Uuid::from_u128(3))],
            )
            .await
            .expect("end run 3 with a stored request no release reads");
            commit(transaction).await.expect("commit");

            let newest = listed(store, location, RunsListing::Newest(10, None)).await;
            let marker = newest.unreadable[0].clone();
            let after_marker = listed(
                store,
                location,
                RunsListing::Newest(1, Some((marker.queued_at, marker.run_id))),
            )
            .await;

            assert_eq!(
                (
                    run_numbers(&newest),
                    run_numbers(&listed(store, location, RunsListing::Newest(2, None)).await),
                    run_numbers(&listed(store, location, RunsListing::Queue(10)).await),
                    run_numbers(&after_marker).0,
                    marker.error,
                ),
                (
                    test_case.expected_newest,
                    test_case.expected_window_of_two,
                    test_case.expected_queue,
                    test_case.expected_after_marker,
                    test_case.expected_error.to_owned(),
                ),
                "{}: the readable runs list, the marker takes its place in each window, and paging on from it continues past it",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_an_unreadable_queued_run_ahead_of_good_ones_when_the_scheduler_claims_then_it_fails_alone_and_the_rest_are_admitted()
 {
    let test_cases = [
        UnreadableQueuedRunTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_queue: (vec![2, 3], vec![1]),
            expected_claims: vec![Some(2), Some(3), None, None],
            expected_status: "failed",
            expected_reason: "run_record_unreadable: missing field `run_id`",
            expected_reason_code: Some(RunReasonCode::RunRecordUnreadable),
        },
        UnreadableQueuedRunTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_queue: (vec![2, 3], vec![1]),
            expected_claims: vec![Some(2), Some(3), None, None],
            expected_status: "failed",
            expected_reason: "run_record_unreadable: missing field `run_id`",
            expected_reason_code: Some(RunReasonCode::RunRecordUnreadable),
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let scope = (location, published.snapshot_id);
            request_runs(
                store,
                &[
                    request(scope, 1, 3, &["orders"]),
                    request(scope, 2, 2, &["products"]),
                    request(scope, 3, 1, &["customers"]),
                ],
            )
            .await;
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET request_json='{}' WHERE run_id=$1",
                vec![Parameter::Id(Uuid::from_u128(1))],
            )
            .await
            .expect("leave run 1 queued with a stored request no release reads");
            commit(transaction).await.expect("commit");
            let queue = run_numbers(&listed(store, location, RunsListing::Queue(10)).await);
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let mut claims: Vec<Option<u128>> = Vec::new();
            for _ in 0..4 {
                claims.push(
                    claim_next_run(store, &lease, &BTreeMap::new(), None)
                        .await
                        .expect("claim past the unreadable run")
                        .map(|claim| claim.request.run_id.as_u128()),
                );
            }
            let ended = rows(
                store,
                "SELECT status, status_reason FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(Uuid::from_u128(1))],
            )
            .await;
            // The run's record doesn't decode, so its listing marker carries no code; the code is on its terminal event.
            let terminated = rows(
                store,
                "SELECT payload FROM recall_events WHERE event_type=$1 AND invocation_id=$2",
                vec![
                    Parameter::Text(RUN_TERMINATED_EVENT.into()),
                    Parameter::Text(format!("scheduler/{}", Uuid::from_u128(1))),
                ],
            )
            .await;
            let reason_code: Option<RunReasonCode> = serde_json::from_value(
                json_column(&terminated[0]["payload"])["change"]["change"]["reason_code"].clone(),
            )
            .expect("a reason code or none");

            assert_eq!(
                (
                    queue,
                    claims,
                    ended[0]["status"].as_str().unwrap_or_default(),
                    ended[0]["status_reason"].as_str().unwrap_or_default(),
                    reason_code,
                ),
                (
                    test_case.expected_queue,
                    test_case.expected_claims,
                    test_case.expected_status,
                    test_case.expected_reason,
                    test_case.expected_reason_code,
                ),
                "{}: the queue names the unreadable run, the scheduler fails it with its decode error and admits the others",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_queued_row_whose_run_id_cannot_be_read_when_the_scheduler_claims_then_it_is_skipped_and_the_rest_are_admitted()
 {
    // PostgreSQL stores run IDs as UUIDs, so only SQLite can hold a run ID that doesn't parse.
    let test_cases = [UnaddressableQueuedRunTestCase {
        description: "SQLite",
        backend: Backend::Sqlite,
        expected_claims: vec![Some(1), Some(2), Some(3), None],
        expected_queued: vec!["not-a-run-id"],
    }];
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("snapshot");
            let scope = (location, published.snapshot_id);
            request_runs(
                store,
                &[
                    request(scope, 1, 3, &["orders"]),
                    request(scope, 2, 2, &["products"]),
                    request(scope, 3, 1, &["customers"]),
                ],
            )
            .await;
            let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
            for (statement, parameters) in [
                (
                    "CREATE TEMP TABLE copied AS SELECT * FROM sqb_runs WHERE run_id=$1",
                    vec![Parameter::Id(Uuid::from_u128(1))],
                ),
                (
                    "UPDATE copied SET run_id='not-a-run-id', request_json='{}', priority=9",
                    vec![],
                ),
                ("INSERT INTO sqb_runs SELECT * FROM copied", vec![]),
            ] {
                (transaction, _) = query(transaction, statement, parameters)
                    .await
                    .expect("queue a row under a run ID no release reads, first in claim order");
            }
            commit(transaction).await.expect("commit");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let mut claims: Vec<Option<u128>> = Vec::new();
            for _ in 0..4 {
                claims.push(
                    claim_next_run(store, &lease, &BTreeMap::new(), None)
                        .await
                        .expect("claim past the unaddressable run")
                        .map(|claim| claim.request.run_id.as_u128()),
                );
            }
            let queued: Vec<String> = rows(
                store,
                "SELECT run_id FROM sqb_runs WHERE status='queued' AND worker_instance IS NULL",
                vec![],
            )
            .await
            .into_iter()
            .map(|row| row["run_id"].as_str().unwrap_or_default().to_owned())
            .collect();

            assert_eq!(
                (claims, queued),
                (
                    test_case.expected_claims,
                    test_case
                        .expected_queued
                        .into_iter()
                        .map(str::to_owned)
                        .collect::<Vec<_>>(),
                ),
                "{}: the scheduler skips the row it can't address, leaves it as it is, and admits the others",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
