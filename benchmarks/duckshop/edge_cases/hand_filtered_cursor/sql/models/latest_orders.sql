MODEL (description "Each order's latest update, filtered by hand on the cursor.",
  materialized incremental,
  incremental_strategy merge,
  unique_key [order_id],
  cursor updated_at,
  cursor_type integer,
);

SELECT order_id, updated_at FROM __seed("order_updates") WHERE updated_at > __cursor_start()
