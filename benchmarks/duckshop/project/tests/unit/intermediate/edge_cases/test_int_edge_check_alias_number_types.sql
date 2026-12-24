TEST (name "int_edge_check_alias_number_types__keeps_keys_and_halves_ratios");

WITH __ref__stg_edge_amount_checks AS (
  SELECT
    v.check_id::VARCHAR AS check_id,
    v.narrow_key::NUMBER(18, 0) AS narrow_key,
    v.wide_key::NUMBER(38, 0) AS wide_key,
    v.ratio::FLOAT AS ratio
  FROM VALUES
    ('AC-01', 7, 7, 0.5),
    ('AC-02', 12, NULL, 2.0),
    ('AC-03', NULL, 40, NULL) AS v(check_id, narrow_key, wide_key, ratio)
),

__expected__int_edge_check_alias_number_types AS (
  SELECT
    'AC-01' AS check_id,
    7::NUMBER(38, 0) AS narrow_key,
    7::NUMBER(38, 0) AS wide_key,
    0.5::FLOAT8 AS ratio,
    0.25::FLOAT4 AS half_ratio
  UNION ALL
  SELECT
    'AC-02' AS check_id,
    12::NUMBER(38, 0) AS narrow_key,
    CAST(NULL AS NUMBER(38, 0)) AS wide_key,
    2.0::FLOAT8 AS ratio,
    1.0::FLOAT4 AS half_ratio
  UNION ALL
  SELECT
    'AC-03' AS check_id,
    CAST(NULL AS NUMBER(38, 0)) AS narrow_key,
    40::NUMBER(38, 0) AS wide_key,
    CAST(NULL AS FLOAT8) AS ratio,
    CAST(NULL AS FLOAT4) AS half_ratio
)
