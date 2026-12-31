MODEL (description "Every order event appended: [defaults] newest_by doesn't apply to an append, so repeated keys stay.",
  materialized incremental,
  incremental_strategy append,
);

SELECT order_id, status, updated_at FROM __seed("order_events")
