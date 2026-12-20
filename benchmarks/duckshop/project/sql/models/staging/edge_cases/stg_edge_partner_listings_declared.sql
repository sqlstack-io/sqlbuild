MODEL (
  description """
    One row per partner listing, its columns listed by a Python macro from the source's declared
    columns, quoted camelCase names included, rather than restated
  """,
  tags [edge_case],
  columns (
    listing_id (type VARCHAR, nullable false, audits [not_null, unique]),
    unit_price_minor (type NUMBER(38, 0)),
    listing_status (type VARCHAR),
  ),
);

WITH src AS (
  SELECT *
  FROM __source("edge__partner_listings")
),

final AS (
  SELECT
    @py.declared_snake_case('edge__partner_listings')
  FROM src AS s
)

SELECT *
FROM final
