SCENARIO (
  description """
    The watermark microbatch order model takes its first-build window from the order dates of its
    fixture, so versions on the first and last fixture days and on a batch boundary are all kept
  """,
  tags ["edge_case"],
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
    ('DW-01', 'SH-1', 'DW-O-5001', 'label_created', '2026-02-20', NULL, 'I', 10, '2026-03-02 00:00:00'),
    ('DW-02', 'SH-2', 'DW-O-5002', 'label_created', '2026-02-26', NULL, 'I', 20, '2026-03-02 00:00:00'),
    ('DW-03', 'SH-3', 'DW-O-5003', 'label_created', '2026-02-27', NULL, 'I', 30, '2026-03-02 00:00:00'),
    ('DW-04', 'SH-3', 'DW-O-5003', 'delivered', '2026-02-27', '2026-03-01', 'U', 31, '2026-03-02 00:00:00'),
    ('DW-05', 'SH-4', 'DW-O-5004', 'label_created', '2026-03-01', NULL, 'I', 40, '2026-03-02 00:00:00') AS v(delivery_id, shipment_id, order_ref, delivery_status, ordered_on, delivered_on, _op, _seq, _loaded_at)
),

__expected__int_edge_delivery_orders_watermarked AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.ordered_on::DATE AS ordered_on
  FROM VALUES
    ('DW-01', 'SH-1', '2026-02-20'),
    ('DW-02', 'SH-2', '2026-02-26'),
    ('DW-03', 'SH-3', '2026-02-27'),
    ('DW-04', 'SH-3', '2026-02-27'),
    ('DW-05', 'SH-4', '2026-03-01') AS v(delivery_id, shipment_id, ordered_on)
)
