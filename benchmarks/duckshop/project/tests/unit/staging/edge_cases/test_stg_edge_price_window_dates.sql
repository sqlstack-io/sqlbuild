TEST (name "stg_edge_price_window_dates__keeps_the_calendar_date_of_each_bound");

WITH __source__edge__price_windows AS (
  SELECT
    v.window_id::VARCHAR AS window_id,
    v.sku::VARCHAR AS sku,
    v.price_minor::NUMBER(38, 0) AS price_minor,
    v.valid_from::TIMESTAMP_NTZ(6) AS valid_from,
    v.valid_to::TIMESTAMP_NTZ(6) AS valid_to,
    v._loaded_at::TIMESTAMP_NTZ AS _loaded_at
  FROM VALUES
    ('PW-1', 'SKU-1', 1999, '2026-01-01 00:00:00', '2026-01-31 23:59:59.999999', '2026-03-06 00:00:00'),
    ('PW-2', 'SKU-2', 500, '2024-02-29 12:00:00', NULL, '2026-03-06 00:00:00') AS v(window_id, sku, price_minor, valid_from, valid_to, _loaded_at)
),

__expected__stg_edge_price_window_dates AS (
  SELECT
    'PW-1' AS window_id,
    'SKU-1' AS sku,
    '2026-01-01'::DATE AS starts_on,
    '2026-01-31'::DATE AS ends_on
  UNION ALL
  SELECT
    'PW-2' AS window_id,
    'SKU-2' AS sku,
    '2024-02-29'::DATE AS starts_on,
    CAST(NULL AS DATE) AS ends_on
)
