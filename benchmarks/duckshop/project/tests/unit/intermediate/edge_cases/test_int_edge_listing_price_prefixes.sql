TEST (name "int_edge_listing_price_prefixes__renames_the_inferred_columns");

WITH __ref__int_edge_listing_price_bands AS (
  SELECT
    v.listing_id,
    v.unit_price::NUMBER(18, 2) AS unit_price,
    v.status_missing
  FROM VALUES
    ('LS-MALLARD-01', 12.99, FALSE),
    ('LS-EIDER-03', 0.05, TRUE) AS v(listing_id, unit_price, status_missing)
),

__expected__int_edge_listing_price_prefixes AS (
  SELECT
    'LS-MALLARD-01' AS band_listing_id,
    12.99::NUMBER(18, 2) AS band_unit_price,
    FALSE AS band_status_missing
  UNION ALL
  SELECT
    'LS-EIDER-03' AS band_listing_id,
    0.05::NUMBER(18, 2) AS band_unit_price,
    TRUE AS band_status_missing
)
