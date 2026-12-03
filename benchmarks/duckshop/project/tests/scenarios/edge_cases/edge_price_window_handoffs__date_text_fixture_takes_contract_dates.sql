SCENARIO (
  description """
    A ref fixture that writes its contract's DATE columns as date text still gives later models
    dates, so date arithmetic over them runs locally as it does in the warehouse
  """,
  tags ["edge_case"],
);

WITH __ref__stg_edge_price_window_dates AS (
  SELECT 'PW-1' AS window_id, 'SKU-1' AS sku, '2026-01-01' AS starts_on, '2026-01-31' AS ends_on
  UNION ALL SELECT 'PW-2', 'SKU-1', '2026-02-01', '2026-02-28'
  UNION ALL SELECT 'PW-3', 'SKU-1', '2026-03-05', '2026-03-31'
  UNION ALL SELECT 'PW-4', 'SKU-2', '2024-02-28', '2024-02-28'
  UNION ALL SELECT 'PW-5', 'SKU-2', '2024-02-29', '2024-12-31'
),

__expected__int_edge_price_window_handoffs AS (
  SELECT
    v.window_id,
    v.next_window_id,
    v.handoff_on::DATE AS handoff_on
  FROM VALUES
    ('PW-1', 'PW-2', '2026-02-01'),
    ('PW-4', 'PW-5', '2024-02-29') AS v(window_id, next_window_id, handoff_on)
)

SELECT 1
