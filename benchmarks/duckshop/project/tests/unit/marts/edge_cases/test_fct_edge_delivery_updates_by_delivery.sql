TEST (
  name "fct_edge_delivery_updates_by_delivery__keeps_delivered_and_undelivered_updates",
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
    ('DU-0004', 'SH-3', 'DS-O-3003', 'delivered', '2026-02-20', '2026-02-25', 'I', 30, '2026-03-01 10:00:00'),
    ('DU-0009', 'SH-2', 'DS-O-3002', 'delivered', '2026-02-28', '2026-03-02', 'U', 21, '2026-03-02 10:00:00'),
    ('DU-0011', 'SH-5', 'DS-O-3005', 'label_created', '2026-03-01', NULL, 'I', 50, '2026-03-02 10:00:00') AS v(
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

__expected__fct_edge_delivery_updates_by_delivery AS (
  SELECT
    v.delivery_id,
    v.delivery_status,
    v.delivered_on::DATE AS delivered_on,
    v._loaded_at::TIMESTAMP_NTZ(9) AS _loaded_at
  FROM VALUES
    ('DU-0004', 'delivered', '2026-02-25', '2026-03-01 10:00:00'),
    ('DU-0009', 'delivered', '2026-03-02', '2026-03-02 10:00:00'),
    ('DU-0011', 'label_created', NULL, '2026-03-02 10:00:00') AS v(
    delivery_id,
    delivery_status,
    delivered_on,
    _loaded_at
  )
)

SELECT 1
