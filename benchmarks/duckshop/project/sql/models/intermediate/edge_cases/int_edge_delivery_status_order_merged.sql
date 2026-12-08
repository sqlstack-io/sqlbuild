MODEL (
  description """
    One row per shipment, copied from the merged delivery status by a merge keyed on the order and
    the shipment. Disabled: a shipment not yet matched to an order has a NULL order_ref, which a
    merge's key equality never matches, so the later build would insert that shipment again; that
    build fails with R014. It is the acceptance case for that refusal; see RUNBOOK.md, "NULL merge
    keys".
  """,
  tags [edge_case],
  enabled false,
  materialized incremental,
  incremental_strategy merge,
  unique_key [order_ref, shipment_id],
  cursor source_loaded_at,
  cursor_type timestamp,
  cursor_grain second,
  cursor_inputs (
    int_edge_delivery_status source_loaded_at,
  ),
  columns (
    shipment_id (type VARCHAR, nullable false, audits [not_null, unique]),
    order_ref (type VARCHAR),
    delivery_status (type VARCHAR),
    latest_seq (type NUMBER(38, 0)),
    source_loaded_at (type TIMESTAMP_NTZ, nullable false, audits [not_null]),
  ),
);

WITH final AS (
  SELECT
    s.shipment_id,
    s.order_ref,
    s.delivery_status,
    s.latest_seq,
    s.source_loaded_at
  FROM __ref("int_edge_delivery_status") AS s
  WHERE
    s.source_loaded_at >= __cursor_start()
    AND s.source_loaded_at < __cursor_end()
)

SELECT *
FROM final
