use sqlbuild_recall::records::models::RecallValue;
use sqlbuild_recall::writer::models::DeliveryStream;

use crate::recall::_helpers::stand_in::Header;
use crate::recall::tests::helpers::{PID, decided, stand_in_deliveries, stand_in_header};
use crate::recall::tests::test_types::{DeliveryStandInTestCase, StandInTestCase};

#[test]
fn given_an_invocation_without_its_header_when_no_more_rows_can_come_then_a_stand_in_names_its_first_heartbeat()
 {
    let test_cases = [
        StandInTestCase {
            description: "a worker stopped during discovery, with no heartbeat, waits out the default stale window",
            header: false,
            heartbeats: vec![],
            decided_after: 89,
            expected_header: Header::Waiting,
        },
        StandInTestCase {
            description: "a worker stopped during discovery gets a stand-in naming no command once the window passes",
            header: false,
            heartbeats: vec![],
            decided_after: 91,
            expected_header: stand_in_header((None, None)),
        },
        StandInTestCase {
            description: "a heartbeat still fresh after the run ended holds the invocation back",
            header: false,
            heartbeats: vec![(-10, 120, Some("build"))],
            decided_after: 100,
            expected_header: Header::Waiting,
        },
        StandInTestCase {
            description: "the stand-in names the command of the earliest heartbeat that recorded one",
            header: false,
            heartbeats: vec![
                (-30, 0, None),
                (-20, 30, Some("build")),
                (-10, 40, Some("test")),
            ],
            decided_after: 41,
            expected_header: stand_in_header((Some("build"), Some(PID))),
        },
        StandInTestCase {
            description: "an invocation whose own header was copied keeps it",
            header: true,
            heartbeats: vec![(-10, 120, Some("build"))],
            decided_after: 0,
            expected_header: Header::Own,
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            decided(&test_case),
            test_case.expected_header,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_copied_invocation_without_its_delivery_rows_when_copied_then_each_stream_gets_an_incomplete_stand_in()
 {
    let test_cases = [
        DeliveryStandInTestCase {
            description: "a worker that died before writing its delivery rows gets one incomplete row per stream",
            own_delivery: false,
            expected_rows: Some(
                DeliveryStream::ALL
                    .iter()
                    .map(|stream| {
                        (
                            RecallValue::Text(stream.as_str().to_owned()),
                            RecallValue::Integer(0),
                        )
                    })
                    .collect(),
            ),
        },
        DeliveryStandInTestCase {
            description: "an invocation whose own delivery rows were copied keeps them",
            own_delivery: true,
            expected_rows: None,
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            stand_in_deliveries(test_case.own_delivery),
            test_case.expected_rows,
            "{}",
            test_case.description
        );
    }
}
