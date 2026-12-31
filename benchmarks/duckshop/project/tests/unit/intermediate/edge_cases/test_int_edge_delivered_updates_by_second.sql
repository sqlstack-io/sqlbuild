TEST (
  name "int_edge_delivered_updates_by_second__keeps_the_delivery_day_the_window_ends_one_second_into",
  cursor_start "2026-03-01 00:00:00",
  cursor_end "2026-03-02 00:00:01",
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
    ('DD-01', 'SH-1', 'DS-O-5001', 'delivered', '2026-02-20', '2026-02-28', 'I', 10, '2026-03-01 10:00:00'),
    ('DD-02', 'SH-2', 'DS-O-5002', 'delivered', '2026-02-21', '2026-03-01', 'I', 20, '2026-03-01 10:00:00'),
    ('DD-03', 'SH-3', 'DS-O-5003', 'delivered', '2026-02-22', '2026-03-02', 'I', 30, '2026-03-02 10:00:00'),
    ('DD-04', 'SH-4', 'DS-O-5004', 'delivered', '2026-02-23', '2026-03-03', 'I', 40, '2026-03-03 10:00:00'),
    ('DD-05', 'SH-5', 'DS-O-5005', 'in_transit', '2026-02-24', NULL, 'I', 50, '2026-03-02 10:00:00') AS v(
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

__expected__int_edge_delivered_updates_by_second AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.delivery_status,
    v.delivered_on::DATE AS delivered_on
  FROM VALUES
    ('DD-02', 'SH-2', 'delivered', '2026-03-01'),
    ('DD-03', 'SH-3', 'delivered', '2026-03-02') AS v(delivery_id, shipment_id, delivery_status, delivered_on)
)

SELECT 1
