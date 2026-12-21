TEST (
  name "int_edge_delivery_orders_watermark_ended_days__keeps_each_order_row",
);

WITH __source__edge__delivery_updates AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    NULL AS order_ref,
    NULL AS delivery_status,
    v.ordered_on::DATE AS ordered_on,
    NULL::DATE AS delivered_on,
    'I' AS _op,
    v._seq::NUMBER(38, 0) AS _seq,
    '2026-03-16 10:00:00'::TIMESTAMP_NTZ AS _loaded_at
  FROM VALUES
    ('DR-01', 'SH-1', '2026-03-13', 1),
    ('DR-02', NULL, '2026-03-20', 2) AS v(delivery_id, shipment_id, ordered_on, _seq)
),

__expected__int_edge_delivery_orders_watermark_ended_days AS (
  SELECT
    'DR-01' AS delivery_id,
    'SH-1' AS shipment_id,
    '2026-03-13'::DATE AS ordered_on
  UNION ALL
  SELECT
    'DR-02' AS delivery_id,
    NULL AS shipment_id,
    '2026-03-20'::DATE AS ordered_on
)
