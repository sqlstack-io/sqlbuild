TEST (name "int_edge_listing_price_bands__converts_minor_units_and_flags_missing_statuses");

WITH __ref__stg_edge_partner_listings_declared AS (
  SELECT
    v.listing_id,
    v.unit_price_minor::NUMBER(38, 0) AS unit_price_minor,
    v.listing_status
  FROM VALUES
    ('LS-MALLARD-01', 1299, 'LIVE'),
    ('LS-TEAL-02', 899, 'Out_Of_Stock'),
    ('LS-EIDER-03', 5, NULL) AS v(listing_id, unit_price_minor, listing_status)
),

__expected__int_edge_listing_price_bands AS (
  SELECT
    'LS-MALLARD-01' AS listing_id,
    12.99::NUMBER(18, 2) AS unit_price,
    FALSE AS status_missing
  UNION ALL
  SELECT
    'LS-TEAL-02' AS listing_id,
    8.99::NUMBER(18, 2) AS unit_price,
    FALSE AS status_missing
  UNION ALL
  SELECT
    'LS-EIDER-03' AS listing_id,
    0.05::NUMBER(18, 2) AS unit_price,
    TRUE AS status_missing
)
