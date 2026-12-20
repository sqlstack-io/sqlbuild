MODEL (description "Orders appended from a model built in the same run.",
  materialized incremental,
  incremental_strategy append,
  cursor ordered_at,
  cursor_type timestamp,
  cursor_grain second,
  append_cursor_inclusive false,
);

SELECT id, ordered_at
FROM __ref("order_copies")
