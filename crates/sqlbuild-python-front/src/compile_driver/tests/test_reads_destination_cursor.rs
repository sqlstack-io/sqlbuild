use crate::compile_driver::_helpers::model_sinks::reads_destination_cursor;
use crate::compile_driver::tests::test_types::ReadsDestinationCursorTestCase;

#[test]
fn given_a_sink_cursor_when_planning_its_read_then_only_a_destination_lookback_reads_the_table() {
    let test_cases = [
        ReadsDestinationCursorTestCase {
            description: "no cursor_column reads nothing",
            settings: "write_strategy = 'append'\n",
            expected_reads: false,
        },
        ReadsDestinationCursorTestCase {
            description: "a cursor_column reads the destination's maximum",
            settings: "write_strategy = 'append'\ncursor_column = 'id'\n",
            expected_reads: true,
        },
        ReadsDestinationCursorTestCase {
            description: "a lookback from the destination still reads its maximum",
            settings: "write_strategy = 'delete_insert'\ncursor_column = 'day'\nlookback = '1d'\n\
                       lookback_from = 'destination'\n",
            expected_reads: true,
        },
        ReadsDestinationCursorTestCase {
            description: "a lookback from now never reads the destination",
            settings: "write_strategy = 'delete_insert'\ncursor_column = 'day'\nlookback = '1d'\n\
                       lookback_from = 'now'\n",
            expected_reads: false,
        },
    ];

    for test_case in test_cases {
        let settings: toml::Table = toml::from_str(test_case.settings).expect("settings");
        assert_eq!(
            reads_destination_cursor(&settings),
            test_case.expected_reads,
            "{}",
            test_case.description
        );
    }
}
