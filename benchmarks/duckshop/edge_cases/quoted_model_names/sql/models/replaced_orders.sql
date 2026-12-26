MODEL (
  description 'Orders replaced by id, in an incremental table with a mixed-case quoted name.',
  materialized incremental,
  incremental_strategy delete_insert,
  unique_key [id],
  alias '"Replaced"',
);

SELECT o.id, o.amount FROM __source("raw_orders") AS o
