TEST (
  name "int_edge_delivered_updates_by_second_staged__keeps_the_delivery_day_the_window_ends_one_second_into",
  cursor_start "2026-03-01 00:00:00",
  cursor_end "2026-03-02 00:00:01",
);

WITH __ref__int_edge_delivered_updates_staged AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.delivery_status,
    v.delivered_on::DATE AS delivered_on
  FROM VALUES
    ('DS-11', 'SH-1', 'delivered', '2026-02-28'),
    ('DS-12', 'SH-2', 'delivered', '2026-03-01'),
    ('DS-13', 'SH-3', 'delivered', '2026-03-02'),
    ('DS-14', 'SH-4', 'delivered', '2026-03-03') AS v(delivery_id, shipment_id, delivery_status, delivered_on)
),

__expected__int_edge_delivered_updates_by_second_staged AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.delivery_status,
    v.delivered_on::DATE AS delivered_on
  FROM VALUES
    ('DS-12', 'SH-2', 'delivered', '2026-03-01'),
    ('DS-13', 'SH-3', 'delivered', '2026-03-02') AS v(delivery_id, shipment_id, delivery_status, delivered_on)
)

SELECT 1
