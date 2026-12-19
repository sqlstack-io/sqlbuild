MODEL (
  description "One row per order with when it was placed, its region and its status.",
);

SELECT
  column1 AS order_id,
  column2::DATE AS ordered_on,
  column3::TIMESTAMP_TZ AS ordered_at,
  column4 AS region,
  column5 AS status,
  column6 AS note
FROM VALUES
  (1, '2024-12-30', '2024-12-30 08:00:00 +00:00', 'north', 'PLACED', ''),
  (2, '2025-02-14', '2025-02-14 09:30:00 +01:00', 'south', 'SHIPPED', 'gift')
