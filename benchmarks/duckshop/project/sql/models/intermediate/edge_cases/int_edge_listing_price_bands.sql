MODEL (
  description """
    One row per partner listing with its price in major units and whether its status is missing.
    It declares no columns, so a macro reading them gets the columns and types the compiler infers
  """,
  tags [edge_case],
  audits [unique (columns [listing_id])],
);

WITH final AS (
  SELECT
    l.listing_id,
    CAST(l.unit_price_minor / 100 AS NUMBER(18, 2)) AS unit_price,
    l.listing_status IS NULL AS status_missing
  FROM __ref("stg_edge_partner_listings_declared") AS l
)

SELECT *
FROM final
