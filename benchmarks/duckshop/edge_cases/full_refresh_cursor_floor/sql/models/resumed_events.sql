MODEL (description "Order events from event 25 on, appended after the table's last event.",
  materialized incremental,
  incremental_strategy append,
  append_cursor_inclusive false,
  cursor event_id,
  cursor_type integer,
  cursor_start 25,
);

SELECT order_id, event_id, amount FROM __seed("order_events")
