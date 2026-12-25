MODEL (
  description 'Orders, an ordinary model name beside the reserved ones.',
  materialized table,
);

SELECT o.id, o.amount FROM __source("raw_orders") AS o
