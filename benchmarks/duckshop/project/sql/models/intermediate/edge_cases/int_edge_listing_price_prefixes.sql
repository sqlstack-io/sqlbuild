MODEL (
  description """
    One row per partner listing, its columns renamed by a Python macro that falls back to every
    column unrenamed when a model lists none, so the fallback never stands in for inferred columns
  """,
  tags [edge_case],
  columns (
    band_listing_id (type VARCHAR, nullable false, audits [not_null, unique]),
    band_unit_price (type NUMBER(18, 2)),
    band_status_missing (type BOOLEAN),
  ),
);

WITH bands AS (
  SELECT *
  FROM __ref("int_edge_listing_price_bands")
),

final AS (
  SELECT
    @py.prefixed_columns('int_edge_listing_price_bands', 'band_')
  FROM bands AS b
)

SELECT *
FROM final
