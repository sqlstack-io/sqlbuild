MODEL (
  description """
    One row per delivery version, built in weekly microbatches by order date. A first build or full
    refresh takes its window from the earliest and latest order date its source holds, filtering the
    source to each batch, so a scenario's fixture gives the window as loaded rows do.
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
