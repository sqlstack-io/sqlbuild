MODEL (
  description """
    One row per partner listing, its columns listed by a Python macro from the inferred columns of
    a model that declares none, rather than restated
  """,
  tags [edge_case],
  columns (
    listing_id (type VARCHAR, nullable false, audits [not_null, unique]),
    unit_price (type NUMBER(18, 2)),
    status_missing (type BOOLEAN),
  ),
);

WITH bands AS (
  SELECT *
  FROM __ref("int_edge_listing_price_bands")
),

final AS (
  SELECT
    @py.inferred_copy('int_edge_listing_price_bands')
  FROM bands AS b
)

SELECT *
FROM final
