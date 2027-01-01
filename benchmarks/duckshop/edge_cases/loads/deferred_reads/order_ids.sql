MODEL (
  materialized incremental,
  incremental_strategy append,
  description "One row per lake order, appended as new order ids arrive.",
  cursor id,
  cursor_type integer
);

SELECT id, amount
FROM __source("lake__orders")
