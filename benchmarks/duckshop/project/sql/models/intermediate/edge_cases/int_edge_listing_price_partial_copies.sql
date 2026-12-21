MODEL (
  description """
    One row per partner listing, its columns listed by a Python macro from a model that declares
    only some of its columns, so the list holds every column that model selects
  """,
  tags [edge_case],
  columns (
    listing_id (type VARCHAR, nullable false, audits [not_null, unique]),
    unit_price (type NUMBER(18, 2)),
    status_missing (type BOOLEAN),
  ),
);

WITH partial AS (
  SELECT *
  FROM __ref("int_edge_listing_price_partial")
),

final AS (
  SELECT
    @py.inferred_copy('int_edge_listing_price_partial')
  FROM partial AS b
)

SELECT *
FROM final
