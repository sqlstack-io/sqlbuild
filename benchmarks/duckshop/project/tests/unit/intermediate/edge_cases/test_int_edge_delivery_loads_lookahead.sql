TEST (name "edge_cases__delivery_loads_lookahead_keeps_every_load_of_the_open_window");

WITH __source__edge__delivery_updates AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.order_ref,
    v.delivery_status,
    v.ordered_on::DATE AS ordered_on,
    NULL::DATE AS delivered_on,
    v._op,
    v._seq::NUMBER(38, 0) AS _seq,
    v._loaded_at::TIMESTAMP_NTZ AS _loaded_at
  FROM VALUES
    ('DL-01', 'SH-1', 'DS-O-4001', 'label_created', '2026-02-27', 'I', 10, '2026-03-01 10:00:00'),
    ('DL-02', 'SH-2', 'DS-O-4002', 'in_transit', '2026-02-28', 'I', 20, '2026-03-02 23:59:59') AS v(delivery_id, shipment_id, order_ref, delivery_status, ordered_on, _op, _seq, _loaded_at)
),

-- The upstream step lists a subset of its columns; both sides compare only those.
__expected__int_edge_delivery_update_versions AS (
  SELECT
    'DL-01' AS delivery_id,
    10 AS version_seq
  UNION ALL
  SELECT
    'DL-02' AS delivery_id,
    20 AS version_seq
),

__expected__int_edge_delivery_loads_lookahead AS (
  SELECT
    'DL-01' AS delivery_id,
    'SH-1' AS shipment_id,
    '2026-03-01 10:00:00'::TIMESTAMP_NTZ(9) AS loaded_at
  UNION ALL
  SELECT
    'DL-02' AS delivery_id,
    'SH-2' AS shipment_id,
    '2026-03-02 23:59:59'::TIMESTAMP_NTZ(9) AS loaded_at
)
