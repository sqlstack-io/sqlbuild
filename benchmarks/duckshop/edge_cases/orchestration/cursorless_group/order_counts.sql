MODEL (
  description 'A table with no cursor, built by a group member that a backfill window cannot bound.',
  materialized table,
);
SELECT count(*) AS order_count FROM __source("raw_orders")
