MODEL (description "Order events from event 25 on, replaced by order.",
  materialized incremental,
  incremental_strategy delete_insert,
  unique_key [order_id],
  cursor event_id,
  cursor_type integer,
  cursor_start 25,
);

SELECT order_id, event_id, amount FROM __seed("order_events")
