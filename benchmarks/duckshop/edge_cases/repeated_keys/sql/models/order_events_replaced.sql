MODEL (description "Every order event replaced by order: [defaults] newest_by doesn't apply to replace_key, so repeated keys stay.",
  materialized incremental,
  incremental_strategy delete_insert,
  replace_key [order_id],
);

SELECT order_id, status, updated_at FROM __seed("order_events")
