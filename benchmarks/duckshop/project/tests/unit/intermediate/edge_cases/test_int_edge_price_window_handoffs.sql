TEST (name "int_edge_price_window_handoffs__pairs_windows_that_start_the_day_after_another_ends");

WITH __ref__stg_edge_price_window_dates AS (
  SELECT
    v.window_id::VARCHAR AS window_id,
    v.sku::VARCHAR AS sku,
    v.starts_on::DATE AS starts_on,
    v.ends_on::DATE AS ends_on
  FROM VALUES
    ('PW-1', 'SKU-1', '2026-01-01', '2026-01-31'),
    ('PW-2', 'SKU-1', '2026-02-01', '2026-02-28'),
    ('PW-3', 'SKU-2', '2026-02-01', '2026-02-28'),
    ('PW-4', 'SKU-1', '2026-03-02', NULL) AS v(window_id, sku, starts_on, ends_on)
),

__expected__int_edge_price_window_handoffs AS (
  SELECT
    'PW-1' AS window_id,
    'PW-2' AS next_window_id,
    '2026-02-01'::DATE AS handoff_on
)
