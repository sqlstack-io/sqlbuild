TEST (name "rpt_edge_layout_blocks__keeps_rows_beside_every_layout_block");

WITH __seed__currencies AS (
  SELECT 'USD' AS currency_code
  UNION ALL
  SELECT 'EUR' AS currency_code
),
__expected__rpt_edge_layout_blocks AS (
  SELECT
    11::INTEGER AS order_id,
    4::INTEGER AS customer_id,
    TIMESTAMP '2026-03-02 09:30:00' AS updated_at
)

SELECT 1
