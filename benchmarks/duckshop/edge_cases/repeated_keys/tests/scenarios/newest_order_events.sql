SCENARIO (description "A scenario builds the keyed models in full, so each order keeps its newest event.");
WITH
__seed__order_events AS (
  SELECT 1 AS order_id, 'placed' AS status, 1 AS updated_at, 1 AS updated_seq
  UNION ALL SELECT 1, 'shipped', 3, 1
  UNION ALL SELECT 1, 'packed', 2, 1
  UNION ALL SELECT 3, 'placed', 4, 1
  UNION ALL SELECT 3, 'paid', 4, 2
),
__expected__latest_order_status AS (
  SELECT 1 AS order_id, 'shipped' AS status
),
__expected__latest_order_sequence AS (
  SELECT 1 AS order_id, 'shipped' AS status
  UNION ALL SELECT 3, 'paid'
)
