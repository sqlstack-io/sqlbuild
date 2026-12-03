MODEL (
  description """
    One row per pair of price windows of one SKU where the second starts the day after the first
    ends, with the date the second window starts
  """,
  tags [edge_case],
  columns (
    window_id (type VARCHAR, nullable false, audits [not_null, unique]),
    next_window_id (type VARCHAR),
    handoff_on (type DATE),
  ),
);

WITH windows AS (
  SELECT
    d.window_id,
    d.sku,
    d.starts_on,
    DATEADD(day, 1, d.ends_on) AS day_after_end
  FROM __ref("stg_edge_price_window_dates") AS d
),

final AS (
  SELECT
    w.window_id,
    n.window_id AS next_window_id,
    n.starts_on AS handoff_on
  FROM windows AS w
  INNER JOIN windows AS n
    ON
      w.sku = n.sku
      AND w.day_after_end = n.starts_on
)

SELECT *
FROM final
