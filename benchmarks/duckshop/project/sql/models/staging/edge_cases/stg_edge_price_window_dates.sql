MODEL (
  description """
    One row per SKU price window with its bounds as calendar dates, under an enforced contract so
    a scenario mocking it with date text gets dates in local runs
  """,
  tags [edge_case],
  contract enforced,
  columns (
    window_id (type VARCHAR, nullable false, audits [not_null, unique]),
    sku (type VARCHAR),
    starts_on (type DATE),
    ends_on (type DATE),
  ),
);

WITH src AS (
  SELECT *
  FROM __source("edge__price_windows")
),

final AS (
  SELECT
    s.window_id::VARCHAR AS window_id,
    s.sku::VARCHAR AS sku,
    s.valid_from::DATE AS starts_on,
    s.valid_to::DATE AS ends_on
  FROM src AS s
)

SELECT *
FROM final
