use crate::model_validation::tests::helpers::{
    block, incremental, map, snapshot, strings, table, validation_outcome,
};
use crate::model_validation::tests::test_types::ValidateTestCase;
use crate::tests::test_types::Value;

#[test]
fn given_a_clickhouse_block_when_validating_then_shapes_and_materializations_are_checked() {
    let test_cases = [
        ValidateTestCase {
            description: "a complete layout on a table",
            config: table(vec![block(
                "clickhouse",
                vec![
                    ("engine", Value::Str("ReplacingMergeTree(updated_at)")),
                    ("order_by", strings(&["customer_id", "toDate(ordered_at)"])),
                    ("partition_by", Value::Str("toYYYYMM(ordered_at)")),
                    ("primary_key", strings(&["customer_id"])),
                    (
                        "table_settings",
                        map(vec![
                            ("index_granularity", Value::Int(4096)),
                            ("allow_nullable_key", Value::Bool(true)),
                        ]),
                    ),
                ],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "a single sorting expression on an incremental model",
            config: incremental(vec![block(
                "clickhouse",
                vec![("order_by", Value::Str("order_id"))],
            )]),
            references: &["ref:orders"],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "layout on a view",
            config: vec![
                ("materialized", Value::Str("view")),
                block(
                    "clickhouse",
                    vec![("partition_by", Value::Str("toYYYYMM(ordered_at)"))],
                ),
            ],
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse (...) is only valid for table and incremental models",
        },
        ValidateTestCase {
            description: "layout on a snapshot",
            config: snapshot(vec![block(
                "clickhouse",
                vec![("order_by", Value::Str("customer_id"))],
            )]),
            references: &["ref:customers"],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse (...) is only valid for table and incremental models",
        },
        ValidateTestCase {
            description: "a shared engine",
            config: table(vec![block(
                "clickhouse",
                vec![("engine", Value::Str("SharedMergeTree"))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "a shared replacing engine with arguments",
            config: table(vec![block(
                "clickhouse",
                vec![("engine", Value::Str("SharedReplacingMergeTree(updated_at)"))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "a replicated replacing engine",
            config: table(vec![block(
                "clickhouse",
                vec![(
                    "engine",
                    Value::Str("ReplicatedReplacingMergeTree(updated_at)"),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse.engine 'ReplicatedReplacingMergeTree(updated_at)' must be a non-replicated MergeTree-family table engine",
        },
        ValidateTestCase {
            description: "a shared engine outside the MergeTree family",
            config: table(vec![block(
                "clickhouse",
                vec![("engine", Value::Str("SharedSet"))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse.engine 'SharedSet' must be a non-replicated MergeTree-family table engine",
        },
        ValidateTestCase {
            description: "a replicated engine",
            config: table(vec![block(
                "clickhouse",
                vec![(
                    "engine",
                    Value::Str("ReplicatedMergeTree('/tables/orders', '{replica}')"),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse.engine 'ReplicatedMergeTree('/tables/orders', '{replica}')' must be a non-replicated MergeTree-family table engine",
        },
        ValidateTestCase {
            description: "an engine outside the MergeTree family",
            config: table(vec![block(
                "clickhouse",
                vec![("engine", Value::Str("Log"))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse.engine 'Log' must be a non-replicated MergeTree-family table engine",
        },
        ValidateTestCase {
            description: "a blank sorting expression",
            config: table(vec![block(
                "clickhouse",
                vec![("order_by", strings(&["customer_id", " "]))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse.order_by must be a SQL expression string or a list of them",
        },
        ValidateTestCase {
            description: "a partition expression that is not a string",
            config: table(vec![block(
                "clickhouse",
                vec![("partition_by", Value::Int(3))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse.partition_by must be a non-empty SQL expression string",
        },
        ValidateTestCase {
            description: "a primary key that is not a sorting prefix",
            config: table(vec![block(
                "clickhouse",
                vec![
                    ("order_by", strings(&["customer_id", "ordered_at"])),
                    ("primary_key", strings(&["ordered_at"])),
                ],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse.primary_key must be a prefix of clickhouse.order_by",
        },
        ValidateTestCase {
            description: "a primary key prefix of a single sorting tuple string",
            config: table(vec![block(
                "clickhouse",
                vec![
                    ("order_by", Value::Str("customer_id, ordered_at")),
                    ("primary_key", Value::Str("customer_id")),
                ],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "a parenthesized sorting tuple with nested calls and quotes",
            config: table(vec![block(
                "clickhouse",
                vec![
                    (
                        "order_by",
                        Value::Str(
                            "(customer_id, toStartOfInterval(ordered_at, INTERVAL 1 day), 'a,b')",
                        ),
                    ),
                    (
                        "primary_key",
                        Value::Str("(customer_id, toStartOfInterval(ordered_at, INTERVAL 1 day))"),
                    ),
                ],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "a primary key string that is not a sorting prefix",
            config: table(vec![block(
                "clickhouse",
                vec![
                    ("order_by", Value::Str("(customer_id, ordered_at)")),
                    ("primary_key", Value::Str("ordered_at")),
                ],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse.primary_key must be a prefix of clickhouse.order_by",
        },
        ValidateTestCase {
            description: "a setting with a list value",
            config: table(vec![block(
                "clickhouse",
                vec![(
                    "table_settings",
                    map(vec![("index_granularity", strings(&["8192"]))]),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': clickhouse.table_settings must map setting names to strings, integers or booleans",
        },
    ];

    for test_case in test_cases {
        let outcome =
            validation_outcome(test_case.config, test_case.references, test_case.query_sql);

        assert_eq!(
            outcome, test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_warehouse_layout_blocks_when_validating_then_each_follows_its_warehouse_rules() {
    let test_cases = [
        ValidateTestCase {
            description: "one model carrying every warehouse's block, as a DuckDB project may",
            config: incremental(vec![
                block(
                    "clickhouse",
                    vec![
                        ("engine", Value::Str("ReplacingMergeTree(version)")),
                        ("order_by", strings(&["event_id"])),
                    ],
                ),
                block(
                    "bigquery",
                    vec![
                        ("partition_by", Value::Str("DATE(event_time)")),
                        ("cluster_by", strings(&["customer_id"])),
                        (
                            "options",
                            map(vec![("partition_expiration_days", Value::Int(90))]),
                        ),
                    ],
                ),
                block(
                    "snowflake",
                    vec![
                        (
                            "cluster_by",
                            strings(&["to_date(event_time)", "customer_id"]),
                        ),
                        (
                            "options",
                            map(vec![("max_data_extension_time_in_days", Value::Int(7))]),
                        ),
                    ],
                ),
                block(
                    "databricks",
                    vec![
                        ("cluster_by", strings(&["customer_id", "event_date"])),
                        (
                            "table_properties",
                            map(vec![("delta.enableChangeDataFeed", Value::Bool(true))]),
                        ),
                    ],
                ),
            ]),
            references: &["ref:orders"],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "a block that is not a block",
            config: table(vec![("bigquery", Value::Str("DATE(event_time)"))]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': bigquery must be a block of layout fields, like bigquery (cluster_by ...)",
        },
        ValidateTestCase {
            description: "a field the warehouse lacks",
            config: table(vec![block(
                "snowflake",
                vec![("partition_by", Value::Str("event_date"))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': snowflake has no layout field 'partition_by'; its fields are: cluster_by, options",
        },
        ValidateTestCase {
            description: "a BigQuery partition by a function BigQuery cannot partition on",
            config: table(vec![block(
                "bigquery",
                vec![("partition_by", Value::Str("toYYYYMM(event_time)"))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': bigquery.partition_by must be a column or a call to one of DATE, DATETIME_TRUNC, DATE_TRUNC, RANGE_BUCKET, TIMESTAMP_TRUNC, like 'DATE(created_at)'",
        },
        ValidateTestCase {
            description: "a BigQuery timestamp partition in lower case",
            config: table(vec![block(
                "bigquery",
                vec![(
                    "partition_by",
                    Value::Str("timestamp_trunc(event_time, MONTH)"),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "five BigQuery clustering columns",
            config: table(vec![block(
                "bigquery",
                vec![("cluster_by", strings(&["a", "b", "c", "d", "e"]))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': bigquery.cluster_by takes at most 4 columns",
        },
        ValidateTestCase {
            description: "a BigQuery clustering expression",
            config: table(vec![block(
                "bigquery",
                vec![("cluster_by", strings(&["DATE(event_time)"]))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': bigquery.cluster_by takes column names, not expressions like 'DATE(event_time)'",
        },
        ValidateTestCase {
            description: "a BigQuery partition option without a partition",
            config: table(vec![block(
                "bigquery",
                vec![(
                    "options",
                    map(vec![("require_partition_filter", Value::Bool(true))]),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': bigquery.options.require_partition_filter needs bigquery.partition_by",
        },
        ValidateTestCase {
            description: "a BigQuery expiration of zero days",
            config: table(vec![block(
                "bigquery",
                vec![
                    ("partition_by", Value::Str("event_date")),
                    (
                        "options",
                        map(vec![("partition_expiration_days", Value::Int(0))]),
                    ),
                ],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': bigquery.options.partition_expiration_days must be a positive whole number of days",
        },
        ValidateTestCase {
            description: "a BigQuery required partition filter",
            config: table(vec![block(
                "bigquery",
                vec![
                    ("partition_by", Value::Str("event_date")),
                    (
                        "options",
                        map(vec![("require_partition_filter", Value::Bool(true))]),
                    ),
                ],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': bigquery.options.require_partition_filter must be false: SQLBuild's merges and checks read the table without a partition filter",
        },
        ValidateTestCase {
            description: "Snowflake retention, which time_travel_retention owns",
            config: table(vec![block(
                "snowflake",
                vec![(
                    "options",
                    map(vec![("data_retention_time_in_days", Value::Int(7))]),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': snowflake.options.data_retention_time_in_days is set by time_travel_retention, not the layout block",
        },
        ValidateTestCase {
            description: "a Snowflake comment, which the model's description owns",
            config: table(vec![block(
                "snowflake",
                vec![("options", map(vec![("comment", Value::Str("Orders"))]))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': snowflake.options.comment is set by description, not the layout block",
        },
        ValidateTestCase {
            description: "a BigQuery description, which the model's description owns",
            config: table(vec![block(
                "bigquery",
                vec![
                    ("partition_by", Value::Str("event_date")),
                    ("options", map(vec![("DESCRIPTION", Value::Str("Orders"))])),
                ],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': bigquery.options.description is set by description, not the layout block",
        },
        ValidateTestCase {
            description: "a Databricks comment property, which the model's description owns",
            config: table(vec![block(
                "databricks",
                vec![(
                    "table_properties",
                    map(vec![("comment", Value::Str("Orders"))]),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': databricks.table_properties.comment is set by description, not the layout block",
        },
        ValidateTestCase {
            description: "Databricks clustering and partitioning together",
            config: table(vec![block(
                "databricks",
                vec![
                    ("cluster_by", strings(&["customer_id"])),
                    ("partition_by", strings(&["event_date"])),
                ],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': databricks.cluster_by and databricks.partition_by cannot both be set: liquid clustering replaces partitioning",
        },
        ValidateTestCase {
            description: "Databricks log retention, which time_travel_retention owns",
            config: table(vec![block(
                "databricks",
                vec![(
                    "table_properties",
                    map(vec![(
                        "delta.logRetentionDuration",
                        Value::Str("interval 30 days"),
                    )]),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': databricks.table_properties.delta.logRetentionDuration is set by time_travel_retention, not the layout block",
        },
        ValidateTestCase {
            description: "the Delta column mapping SQLBuild sets itself",
            config: table(vec![block(
                "databricks",
                vec![(
                    "table_properties",
                    map(vec![("delta.columnMapping.mode", Value::Str("name"))]),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': databricks.table_properties.delta.columnMapping.mode is set by SQLBuild when a migration renames columns",
        },
        ValidateTestCase {
            description: "a misspelled Delta property",
            config: table(vec![block(
                "databricks",
                vec![(
                    "table_properties",
                    map(vec![("delta.enableChangeDatafeeds", Value::Bool(true))]),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': databricks.table_properties.delta.enableChangeDatafeeds is not a Delta table property; the ones a layout block sets are: delta.appendOnly, delta.autoOptimize.autoCompact, delta.autoOptimize.optimizeWrite, delta.checkpointInterval, delta.dataSkippingNumIndexedCols, delta.dataSkippingStatsColumns, delta.enableChangeDataFeed, delta.enableDeletionVectors, delta.enableRowTracking, delta.isolationLevel, delta.randomizeFilePrefixes, delta.setTransactionRetentionDuration, delta.targetFileSize, delta.tuneFileSizesForRewrites",
        },
        ValidateTestCase {
            description: "a user property outside Delta's namespace",
            config: table(vec![block(
                "databricks",
                vec![(
                    "table_properties",
                    map(vec![("owner_team.name", Value::Str("fulfillment"))]),
                )],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
    ];

    for test_case in test_cases {
        let outcome =
            validation_outcome(test_case.config, test_case.references, test_case.query_sql);

        assert_eq!(
            outcome, test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_sqlserver_block_when_validating_then_index_and_materializations_are_checked() {
    let test_cases = [
        ValidateTestCase {
            description: "clustered columnstore on a table",
            config: table(vec![block(
                "sqlserver",
                vec![("index", Value::Str("clustered_columnstore"))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "a clustered rowstore index on listed columns of an incremental model",
            config: incremental(vec![block(
                "sqlserver",
                vec![("index", strings(&["customer_id", "order_id"]))],
            )]),
            references: &["ref:orders"],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "a heap snapshot",
            config: snapshot(vec![block(
                "sqlserver",
                vec![("index", Value::Str("heap"))],
            )]),
            references: &["ref:customers"],
            query_sql: "select 1",
            expected_outcome: "accepted",
        },
        ValidateTestCase {
            description: "an index kind SQL Server tables do not take",
            config: table(vec![block(
                "sqlserver",
                vec![("index", Value::Str("nonclustered"))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': sqlserver.index must be 'clustered_columnstore', 'heap', or a list of columns for a clustered index, like [order_id]",
        },
        ValidateTestCase {
            description: "a field the block lacks",
            config: table(vec![block(
                "sqlserver",
                vec![("order_by", strings(&["order_id"]))],
            )]),
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': sqlserver has no layout field 'order_by'; its fields are: index",
        },
        ValidateTestCase {
            description: "an index on a view",
            config: vec![
                ("materialized", Value::Str("view")),
                block("sqlserver", vec![("index", Value::Str("heap"))]),
            ],
            references: &[],
            query_sql: "select 1",
            expected_outcome: "model 'orders_daily': sqlserver (...) is only valid for table, incremental and snapshot models",
        },
    ];

    for test_case in test_cases {
        let outcome =
            validation_outcome(test_case.config, test_case.references, test_case.query_sql);

        assert_eq!(
            outcome, test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}
