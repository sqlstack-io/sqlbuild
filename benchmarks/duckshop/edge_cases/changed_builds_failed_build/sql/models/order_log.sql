MODEL (
  description "Orders appended by load batch; the inclusive cursor appends the newest batch again on every run.",
  materialized incremental,
  incremental_strategy append,
  cursor load_id,
  cursor_type integer,
);

SELECT order_id, customer_id, load_id FROM __source("raw_orders")
