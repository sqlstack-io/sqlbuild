TEST (mode udf, name "edge_sku_family__splits_at_the_first_hyphen");

WITH input_values AS (
  SELECT v.sku
  FROM VALUES ('bath-0042'), ('GARDEN-7-XL'), ('loose'), ('-7'), (NULL) AS v(sku)
),

__udf_actual__ AS (
  SELECT
    i.sku,
    __udf("edge_sku_family")(i.sku) AS sku_family
  FROM input_values AS i
),

-- Not declared STRICT, so Snowflake calls the handler for NULL and returns its answer.
__udf_expected__ AS (
  SELECT
    v.sku::VARCHAR AS sku,
    v.sku_family::VARCHAR AS sku_family
  FROM VALUES
    ('bath-0042', 'BATH'),
    ('GARDEN-7-XL', 'GARDEN'),
    ('loose', 'UNKNOWN'),
    ('-7', 'UNKNOWN'),
    (NULL, 'UNKNOWN') AS v(sku, sku_family)
)
