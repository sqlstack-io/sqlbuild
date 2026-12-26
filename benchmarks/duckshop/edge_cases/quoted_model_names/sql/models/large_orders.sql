MODEL (
  description 'Orders over 5.00, in a table whose quoted name holds a space.',
  materialized table,
  alias '"large orders"',
);

SELECT o.id, o.amount FROM __source("raw_orders") AS o WHERE o.amount > 5.00
