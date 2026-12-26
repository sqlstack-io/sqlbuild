MODEL (
  description 'Orders merged by id, in an incremental table named by a statement keyword.',
  materialized incremental,
  incremental_strategy merge,
  unique_key [id],
);

SELECT o.id, o.amount FROM __source("raw_orders") AS o
