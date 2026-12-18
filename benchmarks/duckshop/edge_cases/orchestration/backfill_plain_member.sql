MODEL (
  description 'A table with no cursor, built by a group member beside a backfilled cursor model.',
  materialized table,
);
SELECT count(*) AS order_count FROM __source("raw_orders")
