MODEL (
  description "Every column of a named query, selected with COLUMNS(*).",
  materialized table,
  columns (a (description "Column a."), b (description "Column b."))
);

WITH pair AS (SELECT 1 AS a, 2 AS b)
SELECT COLUMNS(*) FROM pair
