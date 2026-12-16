MODEL (
  description """
    One row per basket line with its SKU's family from a project Python function that declares the
    Python the local runs use, so a scenario over it runs the function in DuckDB
  """,
  tags [edge_case],
  columns (
    line_id (type VARCHAR, nullable false, audits [not_null, unique]),
    sku (type VARCHAR),
    sku_family (type VARCHAR),
  ),
);

WITH lines AS (
  SELECT
    l.line_id,
    l.sku
  FROM __ref("stg_edge_basket_lines") AS l
),

final AS (
  SELECT
    l.line_id,
    l.sku,
    __udf("edge_sku_family")(l.sku)::VARCHAR AS sku_family
  FROM lines AS l
)

SELECT *
FROM final
