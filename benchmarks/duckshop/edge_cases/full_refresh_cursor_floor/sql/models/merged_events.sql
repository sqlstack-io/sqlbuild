MODEL (description "Order events from event 25 on, merged by order.",
  materialized incremental,
  incremental_strategy merge,
  unique_key [order_id],
  cursor event_id,
  cursor_type integer,
  cursor_start 25,
);

SELECT order_id, event_id, amount FROM __seed("order_events")
