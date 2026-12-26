MODEL (
  description 'Orders with an amount, in a table named by a join keyword.',
  materialized table,
);

SELECT o.id, o.amount FROM __source("raw_orders") AS o WHERE o.amount > 0
