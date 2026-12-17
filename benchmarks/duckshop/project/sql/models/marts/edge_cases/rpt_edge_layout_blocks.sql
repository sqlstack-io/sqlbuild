MODEL (
  description "Order totals carrying a table layout block for every warehouse; each target applies its own",
  tags [edge_case],
  clickhouse (
    engine 'ReplacingMergeTree(updated_at)',
    order_by [order_id],
    partition_by 'toYYYYMM(updated_at)',
    table_settings (allow_nullable_key true),
  ),
  bigquery (partition_by 'DATE(updated_at)', cluster_by [customer_id],
    options (require_partition_filter false)),
  snowflake (cluster_by ['to_date(updated_at)', customer_id]),
  databricks (cluster_by [customer_id], table_properties (delta.enableChangeDataFeed true)),
  sqlserver (index [order_id]),
  columns (
    order_id (type INTEGER, nullable false, audits [not_null, unique]),
    customer_id (type INTEGER, nullable false),
    updated_at (type TIMESTAMP, nullable false),
  ),
);

WITH final AS (
  SELECT
    11::INTEGER AS order_id,
    4::INTEGER AS customer_id,
    '2026-03-02 09:30:00'::TIMESTAMP AS updated_at
  FROM __seed("currencies")
  WHERE currency_code = 'USD'
)

SELECT order_id, customer_id, updated_at
FROM final
