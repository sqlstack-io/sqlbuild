//! A request at the server's Recall threshold becomes one `server_requests` row with where its time went, kept even when the server stops while storing it; a store that refuses it, or a writer stopped before storing it, leaves the request unaffected and counts the drop.

use std::time::Duration;

use reqwest::StatusCode;

use crate::api::tests::server_requests_helpers::{
    REFUSE_ROWS, SLOW_ROWS, server_request_rows, snapshot_read, stopped_writer,
};
use crate::api::tests::test_types::{ServerRequestTestCase, StoppedWriterTestCase};
use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;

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
            description: "PostgreSQL, a row still being stored when the server stops is kept",
            backend: Backend::Postgres,
            threshold: Some(Duration::ZERO),
            store_setup: SLOW_ROWS,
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
fn given_a_stopped_recall_writer_when_requests_are_still_unstored_then_each_is_counted_as_dropped()
{
    let test_cases = [StoppedWriterTestCase {
        description: "the request being stored and the two queued are dropped, none is kept, and the writer stops at once",
        expected_observed: (3, 0, true),
    }];
    for test_case in test_cases {
        let Some(observed) = run(stopped_writer()) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_observed,
            "{}",
            test_case.description
        );
    }
}
