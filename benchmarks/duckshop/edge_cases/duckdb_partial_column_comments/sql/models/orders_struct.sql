MODEL (
  description "A struct opened into its fields with UNNEST.",
  materialized table,
  columns (a (description "Field a."), b (description "Field b."))
);

SELECT UNNEST({'a': 1, 'b': 2})
