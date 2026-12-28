MODEL (description "Daily events from 2024-01-03 on, keyed by their day as text.",
  materialized incremental,
  incremental_strategy append,
  cursor event_day,
  cursor_type timestamp,
  cursor_grain day,
  cursor_format '%Y-%m-%d',
  cursor_start '2024-01-03',
);

SELECT event_day, amount FROM __seed("daily_events")
