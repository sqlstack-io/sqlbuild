MODEL (
  description 'One row per calendar day, the time spine metrics are filled over.',
  materialized table,
  columns (
    date_day (type DATE, key primary),
  ),
);

SELECT CAST(range AS DATE) AS date_day
FROM range(DATE '2023-01-01', DATE '2027-01-01', INTERVAL 1 DAY)
