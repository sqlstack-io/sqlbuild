MODEL (
  description """
    One row per delivery version, built in weekly watermark microbatches by order date from ended
    days only. A build after missed days catches up every ended day, three weeks at most, oldest
    first, and leaves the day in progress for a later build.
  """,
  tags [edge_case],
  materialized incremental,
  incremental_strategy delete_insert,
  incremental_mode microbatch,
  microbatch_strategy watermark,
  cursor_watermark_mode all,
  cursor ordered_on,
  cursor_type timestamp,
  cursor_grain day,
  batch_size 7d,
  lookback 1d,
  allow_partial_period false,
  microbatch_limit (
    max_batches 3,
    action cap_from_start,
  ),
  cursor_inputs (
    edge__delivery_updates (column ordered_on, roles [filter, watermark]),
  ),
  columns (
    delivery_id (type VARCHAR, nullable false, audits [not_null, unique]),
    shipment_id (type VARCHAR),
    ordered_on (type DATE, nullable false, audits [not_null]),
  ),
);

WITH updates AS (
  SELECT
    u.delivery_id,
    u.shipment_id,
    u.ordered_on
  FROM __source("edge__delivery_updates") AS u
),

final AS (
  SELECT
    u.delivery_id,
    u.shipment_id,
    u.ordered_on
  FROM updates AS u
)

SELECT *
FROM final
