TEST (name "rpt_edge_declared_keys__splits_each_order_into_two_keyed_lines");

WITH __ref__rpt_edge_layout_blocks AS (
  SELECT
    11::INTEGER AS order_id,
    4::INTEGER AS customer_id,
    TIMESTAMP '2026-03-02 09:30:00' AS updated_at
),

__expected__rpt_edge_declared_keys AS (
  SELECT
    11::INTEGER AS order_id,
    1::INTEGER AS line_number,
    4::INTEGER AS customer_id,
    11::INTEGER AS coupon_order_id
  UNION ALL
  SELECT
    11::INTEGER AS order_id,
    2::INTEGER AS line_number,
    4::INTEGER AS customer_id,
    NULL::INTEGER AS coupon_order_id
)

SELECT 1
