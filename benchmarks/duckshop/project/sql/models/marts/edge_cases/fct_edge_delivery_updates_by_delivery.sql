MODEL (
  description """
    Delivery updates appended by delivery date. The first build creates the table, so it keeps the
    updates not yet delivered, whose delivery date is NULL: five in the first load. Later runs
    never pick such updates up.
  """,
  tags [edge_case],
  materialized incremental,
  incremental_strategy append,
  cursor delivered_on,
  cursor_type timestamp,
  cursor_grain day,
  columns (
    delivery_id (type VARCHAR, nullable false, audits [not_null]),
    delivery_status (type VARCHAR),
    delivered_on (type DATE, audits [has_nulls (minimum_rows 5)]),
    _loaded_at (type TIMESTAMP_NTZ),
  ),
);

WITH final AS (
  SELECT
    u.delivery_id,
    u.delivery_status,
    u.delivered_on,
    u._loaded_at
  FROM __source("edge__delivery_updates") AS u
)

SELECT *
FROM final
