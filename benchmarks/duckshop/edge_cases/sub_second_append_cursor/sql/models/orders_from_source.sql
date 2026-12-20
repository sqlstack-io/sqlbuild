MODEL (description "Orders appended from the source.",
  materialized incremental,
  incremental_strategy append,
  cursor ordered_at,
  cursor_type timestamp,
  cursor_grain second,
  append_cursor_inclusive false,
);

SELECT id, ordered_at
FROM __source("raw_orders")
