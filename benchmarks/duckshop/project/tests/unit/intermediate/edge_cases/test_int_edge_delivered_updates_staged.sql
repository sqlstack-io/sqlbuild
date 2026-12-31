TEST (
  name "int_edge_delivered_updates_staged__keeps_only_delivered_updates"
);

WITH __ref__int_edge_delivery_update_versions AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.order_ref,
    v.delivery_status,
    v.ordered_on::DATE AS ordered_on,
    v.delivered_on::DATE AS delivered_on,
    v.is_delete,
    v.version_seq::NUMBER(38, 0) AS version_seq,
    v.loaded_at::TIMESTAMP_NTZ AS loaded_at
  FROM VALUES
    ('DS-01', 'SH-1', 'DS-O-6001', 'delivered', '2026-02-20', '2026-02-28', FALSE, 10, '2026-03-01 10:00:00'),
    ('DS-02', 'SH-2', 'DS-O-6002', 'in_transit', '2026-02-21', NULL, FALSE, 20, '2026-03-01 10:00:00'),
    ('DS-03', 'SH-3', 'DS-O-6003', 'delivered', '2026-02-22', '2026-03-02', FALSE, 30, '2026-03-02 10:00:00') AS v(
    delivery_id,
    shipment_id,
    order_ref,
    delivery_status,
    ordered_on,
    delivered_on,
    is_delete,
    version_seq,
    loaded_at
  )
),

__expected__int_edge_delivered_updates_staged AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.delivery_status,
    v.delivered_on::DATE AS delivered_on
  FROM VALUES
    ('DS-01', 'SH-1', 'delivered', '2026-02-28'),
    ('DS-03', 'SH-3', 'delivered', '2026-03-02') AS v(delivery_id, shipment_id, delivery_status, delivered_on)
)

SELECT 1
