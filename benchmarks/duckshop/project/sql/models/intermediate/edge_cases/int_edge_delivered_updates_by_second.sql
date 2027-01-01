MODEL (
  description """
    One row per delivered update, merged by delivery date through a cursor read at second grain. The
    delivery date is a DATE, so each build's cursor bounds must compare as timestamps against it:
    read as dates, the end bound falls on the newest delivery day and leaves that day out.
  """,
  tags [edge_case],
  materialized incremental,
  incremental_strategy merge,
  unique_key [delivery_id],
  cursor delivered_on,
  cursor_type timestamp,
  cursor_grain second,
  columns (
    delivery_id (type VARCHAR, nullable false, audits [not_null, unique]),
    shipment_id (type VARCHAR, nullable false, audits [not_null]),
    delivery_status (type VARCHAR),
    delivered_on (type DATE, nullable false, audits [not_null]),
  ),
);

WITH final AS (
  SELECT
    u.delivery_id,
    u.shipment_id,
    u.delivery_status,
    u.delivered_on
  FROM __source("edge__delivery_updates") AS u
  WHERE
    u.delivered_on IS NOT NULL
    AND u.delivered_on >= __cursor_start()
    AND u.delivered_on < __cursor_end()
)

SELECT *
FROM final
