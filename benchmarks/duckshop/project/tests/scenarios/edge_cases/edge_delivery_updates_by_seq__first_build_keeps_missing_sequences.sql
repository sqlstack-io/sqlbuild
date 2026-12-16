SCENARIO (
  description """
    The first build of delivery updates appended by load sequence keeps the update whose sequence is
    missing, as a full refresh does, alongside updates on both sides of zero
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
    ('DU-11', 'SH-11', 'DS-O-3101', 'label_created', '2026-03-01', NULL, 'I', -3, '2026-03-01 00:00:00'),
    ('DU-12', 'SH-11', 'DS-O-3101', 'in_transit', '2026-03-01', NULL, 'U', 2, '2026-03-02 00:00:00'),
    ('DU-13', 'SH-12', 'DS-O-3102', 'label_created', '2026-03-01', NULL, 'I', NULL, '2026-03-02 00:00:00') AS v(delivery_id, shipment_id, order_ref, delivery_status, ordered_on, delivered_on, _op, _seq, _loaded_at)
),

__expected__fct_edge_delivery_updates_by_seq AS (
  SELECT
    v.delivery_id,
    v.delivery_status,
    v._seq::NUMBER(38, 0) AS _seq
  FROM VALUES
    ('DU-11', 'label_created', -3),
    ('DU-12', 'in_transit', 2),
    ('DU-13', 'label_created', NULL) AS v(delivery_id, delivery_status, _seq)
)
