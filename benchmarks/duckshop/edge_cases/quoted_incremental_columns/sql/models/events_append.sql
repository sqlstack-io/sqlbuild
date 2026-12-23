MODEL (
  description 'Events with a region code, appending new rows.',
  materialized incremental,
  incremental_strategy append,
  cursor event_date, cursor_type timestamp, cursor_grain day,
  cursor_inputs (raw_events (column event_date, roles [filter, watermark])),
);

SELECT e.id, 0 AS "country code", e.event_date FROM __source("raw_events") AS e
WHERE e.event_date >= __cursor_start() AND e.event_date < __cursor_end()
