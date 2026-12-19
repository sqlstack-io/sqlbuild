MODEL (
  description 'Orders by the day they were placed.',
  materialized incremental,
  incremental_strategy delete_insert,
  cursor ordered_at,
  cursor_type timestamp,
  cursor_grain day,
  cursor_inputs (raw_orders ordered_at),
);

SELECT order_id, ordered_at FROM __source("raw_orders")
