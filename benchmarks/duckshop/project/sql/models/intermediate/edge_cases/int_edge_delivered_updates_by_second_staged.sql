MODEL (
  description """
    One row per delivered update, merged by delivery date through a cursor read at second grain from
    a table built in the same run. The window resolves when the model runs, and its bounds must
    still compare as timestamps against the DATE column: read as dates, the end bound falls on the
    newest delivery day and leaves that day out.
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
    s.delivery_id,
    s.shipment_id,
    s.delivery_status,
    s.delivered_on
  FROM __ref("int_edge_delivered_updates_staged") AS s
  WHERE
    s.delivered_on >= __cursor_start()
    AND s.delivered_on < __cursor_end()
)

SELECT *
FROM final
