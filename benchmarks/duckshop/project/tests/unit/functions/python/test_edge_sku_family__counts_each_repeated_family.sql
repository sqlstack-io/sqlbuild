TEST (mode udf, name "edge_sku_family__counts_each_repeated_family");

WITH input_values AS (
  SELECT v.sku
  FROM VALUES ('bath-0042'), ('loose'), ('BATH-7') AS v(sku)
),

-- The expected side names its column and BATH repeats: the rows compare by position, and each
-- family must appear as many times as expected, so ('BATH'), ('UNKNOWN'), ('UNKNOWN') fails.
__udf_actual__ AS (
  SELECT __udf("edge_sku_family")(i.sku)
  FROM input_values AS i
),

__udf_expected__ AS (
  SELECT v.sku_family::VARCHAR AS sku_family
  FROM VALUES ('BATH'), ('UNKNOWN'), ('BATH') AS v(sku_family)
)
