MODEL (
  description """
    One row per delivery version loaded before the day after the cursor end, so arithmetic on the
    open window's end stays inside every engine's timestamp range
  """,
  tags [edge_case],
  materialized incremental,
  incremental_strategy merge,
  unique_key [delivery_id],
  cursor loaded_at,
  cursor_type timestamp,
  cursor_grain second,
  cursor_inputs (
    int_edge_delivery_update_versions loaded_at,
  ),
  columns (
    delivery_id (type VARCHAR, nullable false, audits [not_null, unique]),
    shipment_id (type VARCHAR, nullable false, audits [not_null]),
    loaded_at (type TIMESTAMP_NTZ),
  ),
);

WITH versions AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.loaded_at
  FROM __ref("int_edge_delivery_update_versions") AS v
),

final AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.loaded_at
  FROM versions AS v
  WHERE
    v.loaded_at >= __cursor_start()
    AND v.loaded_at < DATEADD(DAY, 1, __cursor_end())
)

SELECT *
FROM final
