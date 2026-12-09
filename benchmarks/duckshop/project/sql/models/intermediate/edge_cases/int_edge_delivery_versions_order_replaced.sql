MODEL (
  description """
    Every delivered version of each shipment with a version loaded in the window, replaced as a
    group keyed on the order and the shipment. A shipment not yet matched to an order has a NULL
    order_ref, so its group key is only half known; the later build must still replace the group,
    or its earlier versions appear twice.
  """,
  tags [edge_case],
  materialized incremental,
  incremental_strategy delete_insert,
  replace_key [order_ref, shipment_id],
  cursor source_loaded_at,
  cursor_type timestamp,
  cursor_grain second,
  cursor_inputs (
    edge__delivery_updates _loaded_at,
  ),
  columns (
    delivery_id (type VARCHAR, nullable false, audits [not_null, unique]),
    shipment_id (type VARCHAR, nullable false, audits [not_null]),
    order_ref (type VARCHAR),
    delivery_status (type VARCHAR),
    version_seq (type NUMBER(38, 0)),
    source_loaded_at (type TIMESTAMP_NTZ, nullable false, audits [not_null]),
  ),
);

WITH touched AS (
  SELECT DISTINCT u.shipment_id
  FROM __source("edge__delivery_updates") AS u
  WHERE
    u._loaded_at >= __cursor_start()
    AND u._loaded_at < __cursor_end()
),

final AS (
  SELECT
    v.delivery_id,
    v.shipment_id,
    v.order_ref,
    v.delivery_status,
    v.version_seq,
    MAX(v.loaded_at) OVER (PARTITION BY v.shipment_id) AS source_loaded_at
  FROM __ref("int_edge_delivery_update_versions") AS v
  WHERE
    v.loaded_at < __cursor_end()
    AND v.shipment_id IN (
      SELECT t.shipment_id
      FROM touched AS t
    )
)

SELECT *
FROM final
