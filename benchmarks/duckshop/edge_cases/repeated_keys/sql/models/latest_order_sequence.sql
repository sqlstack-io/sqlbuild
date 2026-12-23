MODEL (description "Each order's newest event, a later column breaking a tie on the first.",
  materialized incremental,
  incremental_strategy delete_insert,
  unique_key [order_id],
  newest_by [updated_at, updated_seq],
);

SELECT order_id, status, updated_at, updated_seq FROM __seed("order_events")
