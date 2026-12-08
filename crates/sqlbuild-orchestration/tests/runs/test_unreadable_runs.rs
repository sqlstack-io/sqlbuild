//! A run row the store can't read is named by a marker in its listing window; the rows beside it still list and page.

use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::runs::tests::helpers::{listed, request, request_runs, run_numbers, snapshot};
use crate::runs::tests::test_types::UnreadableRunTestCase;
use crate::runs::types::RunsListing;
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
