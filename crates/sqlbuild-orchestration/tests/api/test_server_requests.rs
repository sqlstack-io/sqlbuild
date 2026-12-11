//! A request at the server's Recall threshold becomes one `server_requests` row with where its time went, and a store that refuses it, or a server that stops before storing it, leaves the request unaffected and counts the drop.

use std::time::Duration;

use reqwest::StatusCode;

use crate::api::tests::server_requests_helpers::{
    REFUSE_ROWS, requests_at_writer_stop, server_request_rows, snapshot_read,
};
use crate::api::tests::test_types::{ServerRequestTestCase, WriterStopTestCase};
use crate::store::tests::store_helpers::run;
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_a_recall_threshold_when_a_location_reads_its_snapshot_then_each_request_at_it_is_one_row_or_a_counted_drop()
 {
    let test_cases = [
        ServerRequestTestCase {
            description: "SQLite, every request recorded",
            backend: Backend::Sqlite,
            threshold: Some(Duration::ZERO),
            store_setup: &[],
            expected_observed: (StatusCode::OK, vec![snapshot_read()], 0),
        },
        ServerRequestTestCase {
            description: "PostgreSQL, every request recorded",
            backend: Backend::Postgres,
            threshold: Some(Duration::ZERO),
            store_setup: &[],
            expected_observed: (StatusCode::OK, vec![snapshot_read()], 0),
        },
        ServerRequestTestCase {
            description: "the default one-second threshold records no quick request",
            backend: Backend::Sqlite,
            threshold: None,
            store_setup: &[],
            expected_observed: (StatusCode::OK, Vec::new(), 0),
        },
        ServerRequestTestCase {
            description: "a store that refuses the row still answers the request and counts the drop",
            backend: Backend::Sqlite,
            threshold: Some(Duration::ZERO),
            store_setup: REFUSE_ROWS,
            expected_observed: (StatusCode::OK, Vec::new(), 1),
        },
    ];
    for test_case in test_cases {
        let Some(observed) = run(server_request_rows(
            test_case.backend,
            (test_case.threshold, test_case.store_setup),
        )) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_observed,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_requests_queued_for_recall_when_the_writer_stops_then_each_is_stored_or_counted_as_dropped()
 {
    let test_cases = [
        WriterStopTestCase {
            description: "a server that stops before its writer stores the queue counts each request it held",
            queued: 3,
            drained: false,
            expected_dropped_stored: (3, 0),
        },
        WriterStopTestCase {
            description: "a writer that stores the whole queue before it stops drops nothing",
            queued: 3,
            drained: true,
            expected_dropped_stored: (0, 3),
        },
    ];
    for test_case in test_cases {
        let observed = run(requests_at_writer_stop((
            test_case.queued,
            test_case.drained,
        )));
        assert_eq!(
            observed, test_case.expected_dropped_stored,
            "{}",
            test_case.description
        );
    }
}
