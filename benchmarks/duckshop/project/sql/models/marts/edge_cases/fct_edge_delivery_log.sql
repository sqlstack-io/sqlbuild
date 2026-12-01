MODEL (
  description """
    One row per delivered shipment version, appended by delivery date while its input is filtered
    by order date. Disabled: a window's load holds deliveries past the window's end, so an
    incremental run fails with R012 instead of starting the next window past orders it never read.
    It is the acceptance case for that refusal; see RUNBOOK.md, "Rows outside the window".
  """,
  tags [edge_case],
  enabled false,
  materialized incremental,
  incremental_strategy append,
  cursor delivered_on,
  cursor_type timestamp,
  cursor_grain day,
  cursor_inputs (
    edge__delivery_updates ordered_on,
  ),
  columns (
    delivery_id (type VARCHAR, nullable false, audits [not_null]),
    shipment_id (type VARCHAR),
    ordered_on (type DATE),
    delivered_on (type DATE),
  ),
);

WITH updates AS (
  SELECT
    u.delivery_id,
    u.shipment_id,
    u.ordered_on,
    u.delivered_on
  FROM __source("edge__delivery_updates") AS u
),

final AS (
  SELECT
    u.delivery_id,
    u.shipment_id,
    u.ordered_on,
    u.delivered_on
  FROM updates AS u
  WHERE
    u.delivered_on IS NOT NULL
    AND u.ordered_on >= __cursor_start()
    AND u.ordered_on < __cursor_end()
)

SELECT *
FROM final
