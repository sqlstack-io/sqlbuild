MODEL (
  description """
    One row per partner listing with its price band columns. It declares only its key without an
    enforced contract, so a macro reading its columns gets every column it selects
  """,
  tags [edge_case],
  columns (
    listing_id (type VARCHAR, description "The partner listing", audits [not_null, unique]),
  ),
);

WITH final AS (
  SELECT
    b.listing_id,
    b.unit_price,
    b.status_missing
  FROM __ref("int_edge_listing_price_bands") AS b
)

SELECT *
FROM final
