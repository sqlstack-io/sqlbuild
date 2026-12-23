MODEL (
  description 'Events with a region code, written one daily batch at a time.',
  materialized incremental,
  incremental_strategy delete_insert,
  incremental_mode microbatch,
  microbatch_strategy watermark,
  cursor_watermark_mode all,
  cursor event_date, cursor_type timestamp, cursor_grain day,
  cursor_inputs (raw_events (column event_date, roles [filter, watermark])),
  cursor_start "2024-02-29",
  batch_size 1d,
);

SELECT e.id, 0 AS "country code", e.event_date FROM __source("raw_events") AS e
WHERE e.event_date >= __cursor_start() AND e.event_date < __cursor_end()
