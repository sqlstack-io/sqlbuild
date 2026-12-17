MODEL (
  description """
    Delivery status history detected by comparing the status, whose first version starts on the
    shipment's DATE load day. Later versions start at the run's timestamp, so on a warehouse that
    needs one validity type the first version's start is stamped as a timestamp too.
  """,
  tags [edge_case],
  materialized snapshot,
  unique_key [shipment_id],
  snapshot_strategy check,
  check_columns [delivery_status],
  sqlserver (index 'heap'),
  updated_at loaded_on,
  initial_valid_from updated_at,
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
