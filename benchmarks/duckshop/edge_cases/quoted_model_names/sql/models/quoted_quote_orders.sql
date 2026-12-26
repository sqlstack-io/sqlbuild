MODEL (
  description 'Orders replaced by id, in an incremental table whose quoted name holds double quotes.',
  materialized incremental,
  incremental_strategy delete_insert,
  unique_key [id],
  alias '"the ""best"" orders"',
);

SELECT o.id, o.amount FROM __source("raw_orders") AS o
