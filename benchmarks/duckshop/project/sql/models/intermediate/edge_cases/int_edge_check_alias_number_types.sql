MODEL (
  description """
    Reconciliation check keys and ratios under a contract that spells its numbers with Snowflake's
    aliases BYTEINT, FLOAT4 and FLOAT8, which store as NUMBER(38,0) and FLOAT like the columns read
  """,
  tags [edge_case],
  contract enforced,
  columns (
    check_id (type VARCHAR, nullable false, audits [not_null, unique]),
    narrow_key (type BYTEINT),
    wide_key (type BYTEINT),
    ratio (type FLOAT8),
    half_ratio (type FLOAT4),
  ),
);

WITH final AS (
  SELECT
    c.check_id,
    c.narrow_key::NUMBER(38, 0) AS narrow_key,
    c.wide_key,
    c.ratio,
    (c.ratio / 2)::FLOAT4 AS half_ratio
  FROM __ref("stg_edge_amount_checks") AS c
)

SELECT check_id, narrow_key, wide_key, ratio, half_ratio
FROM final
