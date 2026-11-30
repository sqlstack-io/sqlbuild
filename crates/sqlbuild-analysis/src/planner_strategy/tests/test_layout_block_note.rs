use crate::planner_strategy::main::layout_block_note::layout_block_note;
use crate::planner_strategy::models::WarningSeverity;
use crate::planner_strategy::tests::test_types::LayoutBlockNoteTestCase;

#[test]
fn given_layout_blocks_when_planning_then_the_note_names_the_applied_block_and_the_others() {
    let test_cases = [
        LayoutBlockNoteTestCase {
            description: "the adapter's block and two others",
            applied_block: Some("clickhouse"),
            present_blocks: &["bigquery", "clickhouse", "snowflake"],
            expected_message: Some(
                "applies its clickhouse (...) table layout; bigquery (...), snowflake (...) \
                 are for other adapters and not applied",
            ),
        },
        LayoutBlockNoteTestCase {
            description: "only the adapter's block",
            applied_block: Some("databricks"),
            present_blocks: &["databricks"],
            expected_message: Some("applies its databricks (...) table layout"),
        },
        LayoutBlockNoteTestCase {
            description: "a DuckDB target and one warehouse block",
            applied_block: Some("duckdb"),
            present_blocks: &["bigquery"],
            expected_message: Some(
                "applies no table layout; bigquery (...) is for another adapter and not \
                 applied",
            ),
        },
        LayoutBlockNoteTestCase {
            description: "no layout blocks",
            applied_block: Some("clickhouse"),
            present_blocks: &[],
            expected_message: None,
        },
    ];

    for test_case in test_cases {
        let note = layout_block_note(test_case.applied_block, test_case.present_blocks);

        assert_eq!(
            note.as_ref().map(|row| row.message.as_str()),
            test_case.expected_message,
            "{}",
            test_case.description
        );
        assert!(
            note.is_none_or(|row| row.severity == WarningSeverity::Info),
            "{}",
            test_case.description
        );
    }
}
