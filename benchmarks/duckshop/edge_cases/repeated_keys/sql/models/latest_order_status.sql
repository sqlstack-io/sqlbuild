MODEL (description "Each order's newest status, its key repeated across events.",
  materialized incremental,
  incremental_strategy merge,
  unique_key [order_id],
);

-- Order 3's events tie on updated_at, so only the sequence model, which breaks the tie, reads it.
-- A merge refuses a NULL key, so only the sequence model, a delete_insert, reads those events.
SELECT order_id, status, updated_at FROM __seed("order_events") WHERE order_id <> 3
