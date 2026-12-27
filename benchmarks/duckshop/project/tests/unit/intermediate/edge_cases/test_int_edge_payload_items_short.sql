TEST (name "int_edge_payload_items_short__subquery_beside_variant_array_size");

WITH __ref__stg_edge_partner_payloads AS (
  SELECT
    'PM-1' AS message_id,
    PARSE_JSON('{"items": [{"sku": "MALLARD-01"}, {"sku": "TEAL-02"}, {"sku": "EIDER-03"}]}') AS payload
  UNION ALL
  SELECT
    'PM-2',
    PARSE_JSON('{"items": [{"sku": "MALLARD-01"}]}')
  UNION ALL
  SELECT
    'PM-3',
    PARSE_JSON('{"items": []}')
  UNION ALL
  SELECT
    'PM-4',
    PARSE_JSON('{"sku": "MALLARD-01"}')
  UNION ALL
  SELECT
    'PM-5',
    PARSE_JSON('{"items": "MALLARD-01"}')
),

__expected__int_edge_payload_items_short AS (
  SELECT
    'PM-1' AS message_id,
    3 AS item_count,
    0 AS items_short_of_largest
  UNION ALL
  SELECT
    'PM-2' AS message_id,
    1 AS item_count,
    2 AS items_short_of_largest
  UNION ALL
  SELECT
    'PM-3' AS message_id,
    0 AS item_count,
    3 AS items_short_of_largest
  UNION ALL
  SELECT
    'PM-4' AS message_id,
    CAST(NULL AS NUMBER(38, 0)) AS item_count,
    CAST(NULL AS NUMBER(38, 0)) AS items_short_of_largest
  UNION ALL
  SELECT
    'PM-5' AS message_id,
    CAST(NULL AS NUMBER(38, 0)) AS item_count,
    CAST(NULL AS NUMBER(38, 0)) AS items_short_of_largest
)
