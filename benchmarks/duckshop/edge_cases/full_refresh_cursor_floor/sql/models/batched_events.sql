MODEL (description "Daily events from 2024-01-02 on, built one day per batch.",
  materialized incremental,
  incremental_strategy delete_insert,
  incremental_mode microbatch,
  microbatch_strategy watermark,
  cursor_watermark_mode all,
  batch_size 1d,
  cursor event_at,
  cursor_type timestamp,
  cursor_grain day,
  cursor_start '2024-01-02',
  cursor_inputs (daily_events (column event_at, roles [filter, watermark])),
);

SELECT event_at, amount FROM __seed("daily_events")
