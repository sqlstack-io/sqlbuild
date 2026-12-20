MODEL (
  description 'One row per order.',
  materialized table,
  columns (
    order_id (type INTEGER, key primary),
    customer_id (type INTEGER, references (to __ref("dim_users"), field "user_id")),
    ordered_at (type TIMESTAMP),
    status (type VARCHAR),
    net_amount (type DECIMAL(18, 2)),
  ),
  semantic (
    default_time_dimension ordered_at (granularity day),
    dimensions (
      status (description "Whether the order was paid or refunded."),
      order_month (expr "date_trunc('month', ordered_at)"),
    ),
    metrics (
      total_revenue (agg sum, expr net_amount, filter "status = 'paid'"),
      order_count (agg count_distinct, expr order_id, filter "status = 'paid'"),
      avg_order_value (expr "total_revenue / order_count"),
      revenue_prior_year (metric total_revenue, time_shift "-1 year"),
    ),
  ),
);

SELECT *
FROM __seed("raw_orders")
