MODEL (
  description 'One row per refund of an order.',
  materialized table,
  columns (
    refund_id (type BIGINT, key primary),
    order_id (type BIGINT, references (to __ref("orders"), field "order_id")),
    refunded_at (type TIMESTAMP),
    reason (type VARCHAR),
    refund_amount (type DECIMAL(12, 2)),
  ),
  semantic (
    default_time_dimension refunded_at (granularity day),
    dimensions [reason],
    metrics (
      refunded_amount (agg sum, expr refund_amount),
      refund_count (agg count, expr refund_id),
    ),
  ),
);

SELECT *
FROM __seed("raw_refunds")
