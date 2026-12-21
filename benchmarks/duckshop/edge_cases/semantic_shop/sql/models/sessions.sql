MODEL (
  description 'One row per web session.',
  materialized table,
  columns (
    session_id (type BIGINT, key primary),
    customer_id (type BIGINT, references (to __ref("customers"), field "customer_id")),
    started_at (type TIMESTAMP),
    device (type VARCHAR),
    landing_page (type VARCHAR),
  ),
  semantic (
    default_time_dimension started_at (granularity day),
    dimensions [device, landing_page],
    metrics (
      session_count (agg count, expr session_id),
      visitors (agg count_distinct, expr customer_id),
    ),
  ),
);

SELECT *
FROM __seed("raw_sessions")
