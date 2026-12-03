MODEL (
  description """
    Version history of each shipment's delivery status whose first version starts on the run's
    day rather than its load day. Its `updated_at` is a DATE, so on a warehouse that needs one
    validity type the run's time it stamps on a first version is a DATE too.
  """,
  tags [edge_case],
  materialized snapshot,
  unique_key [shipment_id],
  snapshot_strategy timestamp,
  updated_at loaded_on,
  initial_valid_from execution_time,
  columns (
    shipment_id (type VARCHAR, nullable false, audits [not_null]),
    delivery_status (type VARCHAR),
    is_deleted (type BOOLEAN),
    loaded_on (type DATE, nullable false, audits [not_null]),
  ),
);

WITH status AS (
  SELECT *
  FROM __ref("int_edge_delivery_status")
),

final AS (
  SELECT
    s.shipment_id,
    s.delivery_status,
    s.is_deleted,
    s.source_loaded_at::DATE AS loaded_on
  FROM status AS s
)

SELECT *
FROM final
