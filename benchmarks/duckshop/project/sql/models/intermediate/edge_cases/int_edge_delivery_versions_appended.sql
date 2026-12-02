MODEL (
  description """
    One row per delivered version, appended load by load with an exclusive cursor into a table named
    by its alias. The first build has no rows yet, so it must keep the versions at the earliest load
    time; later builds start at the aliased table's watermark and skip the load they already
    appended.
  """,
  tags [edge_case],
  alias edge_delivery_versions_log,
  materialized incremental,
  incremental_strategy append,
  cursor loaded_at,
  cursor_type timestamp,
  cursor_grain second,
  append_cursor_inclusive false,
  cursor_inputs (
    edge__delivery_updates _loaded_at,
  ),
  columns (
    delivery_id (type VARCHAR, nullable false, audits [not_null, unique]),
    shipment_id (type VARCHAR, nullable false, audits [not_null]),
    delivery_status (type VARCHAR),
    version_seq (type NUMBER(38, 0)),
    loaded_at (type TIMESTAMP_NTZ, nullable false, audits [not_null]),
  ),
);

WITH final AS (
  SELECT
    u.delivery_id,
    u.shipment_id,
    u.delivery_status,
    u._seq AS version_seq,
    u._loaded_at AS loaded_at
  FROM __source("edge__delivery_updates") AS u
)

SELECT *
FROM final
