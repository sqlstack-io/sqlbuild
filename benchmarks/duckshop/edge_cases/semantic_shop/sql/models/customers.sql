MODEL (
  description 'One row per customer.',
  materialized table,
  columns (
    customer_id (type BIGINT, key primary),
    region_id (type BIGINT, references (to __ref("regions"), field "region_id")),
    signed_up_at (type TIMESTAMP),
    acquisition_channel (type VARCHAR),
    is_employee (type BOOLEAN),
  ),
  semantic (
    default_time_dimension signed_up_at (granularity day),
    dimensions [acquisition_channel, is_employee],
    metrics (
      customer_count (agg count_distinct, expr customer_id),
    ),
  ),
);

SELECT *
FROM __seed("raw_customers")
