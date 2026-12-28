MODEL (description "Events from 08:00 UTC, written as 03:00 at UTC-5.",
  materialized incremental,
  incremental_strategy append,
  cursor seen_at,
  cursor_type timestamp,
  cursor_grain minute,
  cursor_start "2026-12-24 03:00:00-05:00",
);

SELECT id, seen_at
FROM __seed("raw_events")
