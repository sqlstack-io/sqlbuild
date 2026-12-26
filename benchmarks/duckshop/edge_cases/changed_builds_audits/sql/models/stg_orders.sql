MODEL (
  description "Staged orders.",
  materialized table,
  columns (order_id (audits [order_below_limit])),
);
SELECT order_id, customer_id FROM __source("raw_orders")
