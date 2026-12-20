MODEL (
  description 'One row per calendar day, the time spine metrics are filled over.',
  materialized table,
  columns (
    date_day (type DATE, key primary),
  ),
);

SELECT CAST(day_start AS DATE) AS date_day
FROM generate_series(TIMESTAMP '2026-01-01', TIMESTAMP '2026-12-31', INTERVAL 1 DAY) AS days(day_start)
