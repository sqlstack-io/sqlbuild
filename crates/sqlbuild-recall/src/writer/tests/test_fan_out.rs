//! A fanned-out session writes every batch to its primary store and stops its sink at the first batch the sink misses.

use crate::writer::models::DeliveryStream;
use crate::writer::tests::helpers::fanned_out;
use crate::writer::tests::test_types::{FanOutTestCase, FannedOut, ScriptedStore};

#[test]
fn given_a_fanned_out_session_when_the_sink_misses_a_batch_then_it_gets_no_delivery_rows() {
    let streams: usize = DeliveryStream::ALL.len();
    let test_cases = [
        FanOutTestCase {
            description: "a sink that takes every batch also gets the delivery rows",
            sink: ScriptedStore::default(),
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: streams,
                flush_complete: true,
                stopped_notices: 0,
            },
        },
        FanOutTestCase {
            description: "a sink that misses the first batch is stopped before the delivery rows",
            sink: ScriptedStore {
                refused: 1,
                ..ScriptedStore::default()
            },
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: 0,
                flush_complete: true,
                stopped_notices: 1,
            },
        },
        FanOutTestCase {
            description: "an unreachable sink leaves the primary writing alone",
            sink: ScriptedStore {
                unreachable: true,
                ..ScriptedStore::default()
            },
            expected_fan_out: FannedOut {
                primary_delivery_rows: streams,
                sink_delivery_rows: 0,
                flush_complete: true,
                stopped_notices: 1,
            },
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            fanned_out(test_case.sink),
            test_case.expected_fan_out,
            "{}",
            test_case.description
        );
    }
}
