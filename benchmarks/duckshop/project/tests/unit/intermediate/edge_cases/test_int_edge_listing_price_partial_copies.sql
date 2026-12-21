TEST (name "int_edge_listing_price_partial_copies__lists_every_selected_column");

WITH __ref__int_edge_listing_price_partial AS (
  SELECT
    v.listing_id,
    v.unit_price::NUMBER(18, 2) AS unit_price,
    v.status_missing
  FROM VALUES
    ('LS-TEAL-02', 4.50, FALSE),
    ('LS-SCAUP-07', 0.99, TRUE) AS v(listing_id, unit_price, status_missing)
),

__expected__int_edge_listing_price_partial_copies AS (
  SELECT
    'LS-TEAL-02' AS listing_id,
    4.50::NUMBER(18, 2) AS unit_price,
    FALSE AS status_missing
  UNION ALL
  SELECT
    'LS-SCAUP-07' AS listing_id,
    0.99::NUMBER(18, 2) AS unit_price,
    TRUE AS status_missing
)
