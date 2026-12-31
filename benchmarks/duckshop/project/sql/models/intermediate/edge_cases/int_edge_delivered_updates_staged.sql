MODEL (
  description """
    One row per delivered update, rebuilt as a table in the same run as the merge that reads it by
    delivery date, so that merge resolves its cursor window when it runs
  """,
  tags [edge_case],
  materialized table,
  columns (
    delivery_id (type VARCHAR, nullable false, audits [not_null, unique]),
    shipment_id (type VARCHAR, nullable false, audits [not_null]),
    delivery_status (type VARCHAR),
    delivered_on (type DATE, nullable false, audits [not_null]),
  ),
);

WITH final AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.delivery_status,
    v.delivered_on
  FROM __ref("int_edge_delivery_update_versions") AS v
  WHERE v.delivered_on IS NOT NULL
)

SELECT *
FROM final
