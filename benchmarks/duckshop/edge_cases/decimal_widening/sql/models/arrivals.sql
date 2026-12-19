MODEL (
  description "Arrivals whose amount needs more digits on a later build.",
  materialized incremental,
  incremental_strategy append,
  on_schema_change append_new_columns,
);

SELECT 1.5 AS amount
