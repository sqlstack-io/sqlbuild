use crate::planner_strategy::main::physical_layout_warning::physical_layout_warning;
use crate::planner_strategy::models::MaterializationType;
use crate::planner_strategy::tests::test_types::PhysicalLayoutWarningTestCase;

const MONTHLY: &str = r#"{"config": {"materialized": "incremental", "clickhouse": {"partition_by": "toYYYYMM(ordered_at)"}}}"#;
const WEEKLY_SORTED: &str = r#"{"config": {"materialized": "incremental", "clickhouse": {"order_by": ["order_id"], "partition_by": "toMonday(ordered_at)"}}}"#;
const MONTHLY_RETAGGED: &str = r#"{"config": {"materialized": "incremental", "clickhouse": {"partition_by": "toYYYYMM(ordered_at)"}, "tags": ["daily"]}}"#;
const MONTHLY_UNLAID: &str = r#"{"config": {"materialized": "incremental"}}"#;
const LEGACY_WEEKLY_SORTED: &str = r#"{"config": {"materialized": "incremental", "order_by": ["order_id"], "partition_by": "toMonday(ordered_at)"}}"#;
const LEGACY_UNSORTED: &str =
    r#"{"config": {"materialized": "incremental", "partition_by": "toMonday(ordered_at)"}}"#;
const BIGQUERY_DAILY: &str = r#"{"config": {"materialized": "incremental", "bigquery": {"partition_by": "DATE(ordered_at)"}}}"#;
const SNOWFLAKE_SORTED: &str = r#"{"config": {"materialized": "incremental", "clickhouse": {"partition_by": "toYYYYMM(ordered_at)"}, "snowflake": {"cluster_by": ["order_id"]}}}"#;

#[test]
fn given_changed_layout_when_planning_then_only_kept_incremental_tables_warn() {
    let test_cases = [
        PhysicalLayoutWarningTestCase {
            description: "incremental run keeps the old layout",
            materialization: MaterializationType::Incremental,
            table_recreated: false,
            applied_block: Some("clickhouse"),
            previous_metadata_json: Some(MONTHLY),
            current_metadata_json: WEEKLY_SORTED,
            expected_message: Some(
                "orders: clickhouse.order_by, clickhouse.partition_by changed, but the existing table keeps its old \
                 physical layout; a full refresh (`sqb build orders --full-refresh`) rebuilds it \
                 with the new layout",
            ),
        },
        PhysicalLayoutWarningTestCase {
            description: "a rebuilt incremental table takes the new layout",
            materialization: MaterializationType::Incremental,
            table_recreated: true,
            applied_block: Some("clickhouse"),
            previous_metadata_json: Some(MONTHLY),
            current_metadata_json: WEEKLY_SORTED,
            expected_message: None,
        },
        PhysicalLayoutWarningTestCase {
            description: "a table model is always rebuilt",
            materialization: MaterializationType::Table,
            table_recreated: true,
            applied_block: Some("clickhouse"),
            previous_metadata_json: Some(MONTHLY),
            current_metadata_json: WEEKLY_SORTED,
            expected_message: None,
        },
        PhysicalLayoutWarningTestCase {
            description: "other config changes",
            materialization: MaterializationType::Incremental,
            table_recreated: false,
            applied_block: Some("clickhouse"),
            previous_metadata_json: Some(MONTHLY),
            current_metadata_json: MONTHLY_RETAGGED,
            expected_message: None,
        },
        PhysicalLayoutWarningTestCase {
            description: "a layout block removed from a kept table",
            materialization: MaterializationType::Incremental,
            table_recreated: false,
            applied_block: Some("clickhouse"),
            previous_metadata_json: Some(MONTHLY),
            current_metadata_json: MONTHLY_UNLAID,
            expected_message: Some(
                "orders: clickhouse.partition_by changed, but the existing table keeps its old \
                 physical layout; a full refresh (`sqb build orders --full-refresh`) rebuilds it \
                 with the new layout",
            ),
        },
        PhysicalLayoutWarningTestCase {
            description: "no recorded build",
            materialization: MaterializationType::Incremental,
            table_recreated: false,
            applied_block: Some("clickhouse"),
            previous_metadata_json: None,
            current_metadata_json: WEEKLY_SORTED,
            expected_message: None,
        },
        PhysicalLayoutWarningTestCase {
            description: "a build recorded before layout blocks with the same clickhouse fields",
            materialization: MaterializationType::Incremental,
            table_recreated: false,
            applied_block: Some("clickhouse"),
            previous_metadata_json: Some(LEGACY_WEEKLY_SORTED),
            current_metadata_json: WEEKLY_SORTED,
            expected_message: None,
        },
        PhysicalLayoutWarningTestCase {
            description: "a build recorded before layout blocks with another clickhouse sorting key",
            materialization: MaterializationType::Incremental,
            table_recreated: false,
            applied_block: Some("clickhouse"),
            previous_metadata_json: Some(LEGACY_UNSORTED),
            current_metadata_json: WEEKLY_SORTED,
            expected_message: Some(
                "orders: clickhouse.order_by changed, but the existing table keeps its old \
                 physical layout; a full refresh (`sqb build orders --full-refresh`) rebuilds it \
                 with the new layout",
            ),
        },
        PhysicalLayoutWarningTestCase {
            description: "flat keys another adapter ignored are not its layout",
            materialization: MaterializationType::Incremental,
            table_recreated: false,
            applied_block: Some("bigquery"),
            previous_metadata_json: Some(LEGACY_UNSORTED),
            current_metadata_json: BIGQUERY_DAILY,
            expected_message: Some(
                "orders: bigquery.partition_by changed, but the existing table keeps its old \
                 physical layout; a full refresh (`sqb build orders --full-refresh`) rebuilds it \
                 with the new layout",
            ),
        },
        PhysicalLayoutWarningTestCase {
            description: "a block the adapter does not apply",
            materialization: MaterializationType::Incremental,
            table_recreated: false,
            applied_block: Some("clickhouse"),
            previous_metadata_json: Some(MONTHLY),
            current_metadata_json: SNOWFLAKE_SORTED,
            expected_message: None,
        },
        PhysicalLayoutWarningTestCase {
            description: "an adapter without layout blocks",
            materialization: MaterializationType::Incremental,
            table_recreated: false,
            applied_block: None,
            previous_metadata_json: Some(MONTHLY),
            current_metadata_json: WEEKLY_SORTED,
            expected_message: None,
        },
    ];

    for test_case in test_cases {
        let warning = physical_layout_warning(
            "orders",
            (test_case.materialization, test_case.table_recreated),
            test_case.applied_block,
            (
                test_case.previous_metadata_json,
                Some(test_case.current_metadata_json),
            ),
        );

        assert_eq!(
            warning.as_ref().map(|row| row.message.as_str()),
            test_case.expected_message,
            "{}",
            test_case.description
        );
    }
}
