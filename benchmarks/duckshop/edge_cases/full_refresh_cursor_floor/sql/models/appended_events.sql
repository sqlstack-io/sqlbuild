MODEL (description "Order events from event 25 on, appended.",
  materialized incremental,
  incremental_strategy append,
  cursor event_id,
  cursor_type integer,
  cursor_start 25,
);

SELECT order_id, event_id, amount FROM __seed("order_events")
