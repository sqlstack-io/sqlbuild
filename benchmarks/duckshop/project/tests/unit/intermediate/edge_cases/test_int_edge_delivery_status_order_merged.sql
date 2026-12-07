TEST (
  name "int_edge_delivery_status_order_merged__emits_shipments_without_an_order_in_the_window",
  cursor_start "2026-03-02 00:00:00",
  cursor_end "2026-03-03 00:00:00",
);

WITH __ref__int_edge_delivery_status AS (
  SELECT
    v.shipment_id,
    v.order_ref,
    v.delivery_status,
    v.ordered_on::DATE AS ordered_on,
    v.delivered_on::DATE AS delivered_on,
    v.is_deleted,
    v.latest_seq::NUMBER(38, 0) AS latest_seq,
    v.source_loaded_at::TIMESTAMP_NTZ AS source_loaded_at
  FROM VALUES
    ('SH-1', 'DS-O-3001', 'in_transit', '2026-02-27', NULL, FALSE, 12, '2026-03-02 10:00:00'),
    ('SH-6', NULL, 'in_transit', '2026-02-28', NULL, FALSE, 61, '2026-03-02 10:00:00'),
    ('SH-7', NULL, 'label_created', '2026-02-28', NULL, FALSE, 70, '2026-03-01 10:00:00'),
    ('SH-8', NULL, 'label_created', '2026-03-02', NULL, FALSE, 80, '2026-03-03 00:00:00') AS v(
    shipment_id,
    order_ref,
    delivery_status,
    ordered_on,
    delivered_on,
    is_deleted,
    latest_seq,
    source_loaded_at
  )
),

__expected__int_edge_delivery_status_order_merged AS (
  SELECT
    'SH-1' AS shipment_id,
    'DS-O-3001' AS order_ref,
    'in_transit' AS delivery_status,
    12 AS latest_seq,
    '2026-03-02 10:00:00'::TIMESTAMP_NTZ(9) AS source_loaded_at
  UNION ALL
  SELECT
    'SH-6' AS shipment_id,
    NULL AS order_ref,
    'in_transit' AS delivery_status,
    61 AS latest_seq,
    '2026-03-02 10:00:00'::TIMESTAMP_NTZ(9) AS source_loaded_at
)

SELECT 1
