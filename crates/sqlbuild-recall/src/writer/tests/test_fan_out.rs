//! A fanned-out session writes every batch to its primary store and stops its sink at the first batch the sink misses, the primary will be sent again, or the sink is too slow for.

use std::time::Duration;

use crate::schema::models::Table;
use crate::writer::models::DeliveryStream;
use crate::writer::tests::helpers::fanned_out;
use crate::writer::tests::test_types::{FanOutTestCase, FannedOut, ScriptedStore};

#[test]
fn given_a_fanned_out_session_when_the_sink_misses_a_batch_then_it_gets_no_delivery_rows() {
    let streams: usize = DeliveryStream::ALL.len();
    let test_cases = [
        FanOutTestCase {
            description: "a sink that takes every batch also gets the header and the delivery rows",
            primary: ScriptedStore::default(),
            sink: ScriptedStore::default(),
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: streams,
                sink_headers: 1,
                flush_complete: true,
                stopped_notices: 0,
                closed_within_budget: true,
            },
        },
        FanOutTestCase {
            description: "a sink that misses its first batch is stopped before the delivery rows",
            primary: ScriptedStore::default(),
            sink: ScriptedStore {
                refused: 1,
                ..ScriptedStore::default()
            },
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: 0,
                sink_headers: 0,
                flush_complete: true,
                stopped_notices: 1,
                closed_within_budget: true,
            },
        },
        FanOutTestCase {
            description: "an unreachable sink leaves the primary writing alone",
            primary: ScriptedStore::default(),
            sink: ScriptedStore {
                unreachable: true,
                ..ScriptedStore::default()
            },
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: 0,
                sink_headers: 0,
                flush_complete: true,
                stopped_notices: 1,
                closed_within_budget: true,
            },
        },
        FanOutTestCase {
            description: "a batch the primary refuses for good still reaches the sink, which has no gap",
            primary: ScriptedStore {
                refused: 1,
                lasting: true,
                ..ScriptedStore::default()
            },
            sink: ScriptedStore::default(),
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: streams,
                sink_headers: 1,
                flush_complete: false,
                stopped_notices: 0,
                closed_within_budget: true,
            },
        },
        FanOutTestCase {
            description: "a batch the primary is sent again stops the sink, which would hold it twice",
            primary: ScriptedStore {
                refused: 1,
                ..ScriptedStore::default()
            },
            sink: ScriptedStore::default(),
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: 0,
                sink_headers: 0,
                flush_complete: true,
                stopped_notices: 1,
                closed_within_budget: true,
            },
        },
        FanOutTestCase {
            description: "a sink slower than the whole shutdown budget never holds the primary up or the session past it",
            primary: ScriptedStore::default(),
            sink: ScriptedStore {
                delay: Duration::from_secs(3),
                ..ScriptedStore::default()
            },
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: 0,
                sink_headers: 0,
                flush_complete: true,
                stopped_notices: 1,
                closed_within_budget: true,
            },
        },
        FanOutTestCase {
            description: "a table the sink refuses in its closing batch keeps the delivery rows out of it",
            primary: ScriptedStore::default(),
            sink: ScriptedStore {
                refused_table: Some(Table::Output),
                ..ScriptedStore::default()
            },
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: 0,
                sink_headers: 1,
                flush_complete: true,
                stopped_notices: 1,
                closed_within_budget: true,
            },
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            fanned_out(test_case.primary, test_case.sink),
            test_case.expected_fan_out,
            "{}",
            test_case.description
        );
    }
}
