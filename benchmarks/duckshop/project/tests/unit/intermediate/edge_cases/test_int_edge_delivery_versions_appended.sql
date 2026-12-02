TEST (
  name "int_edge_delivery_versions_appended__keeps_each_version_with_its_load_time",
);

WITH __source__edge__delivery_updates AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.order_ref,
    v.delivery_status,
    v.ordered_on::DATE AS ordered_on,
    v.delivered_on::DATE AS delivered_on,
    v._op,
    v._seq::NUMBER(38, 0) AS _seq,
    v._loaded_at::TIMESTAMP_NTZ AS _loaded_at
  FROM VALUES
    ('DU-0001', 'SH-1', 'DS-O-3001', 'label_created', '2026-02-27', NULL, 'I', 10, '2026-03-01 10:00:00'),
    ('DU-0006', 'SH-1', 'DS-O-3001', 'picked_up', '2026-02-27', NULL, 'U', 11, '2026-03-02 10:00:00') AS v(
    delivery_id,
    shipment_id,
    order_ref,
    delivery_status,
    ordered_on,
    delivered_on,
    _op,
    _seq,
    _loaded_at
  )
),

__expected__int_edge_delivery_versions_appended AS (
  SELECT
    'DU-0001' AS delivery_id,
    'SH-1' AS shipment_id,
    'label_created' AS delivery_status,
    10 AS version_seq,
    '2026-03-01 10:00:00'::TIMESTAMP_NTZ(9) AS loaded_at
  UNION ALL
  SELECT
    'DU-0006' AS delivery_id,
    'SH-1' AS shipment_id,
    'picked_up' AS delivery_status,
    11 AS version_seq,
    '2026-03-02 10:00:00'::TIMESTAMP_NTZ(9) AS loaded_at
)

SELECT 1
