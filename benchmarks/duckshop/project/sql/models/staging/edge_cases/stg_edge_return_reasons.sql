MODEL (
  description """
    One row per return reason, read from a source declared in a folder below sql/sources/
  """,
  tags [edge_case],
  columns (
    reason_code (type VARCHAR, nullable false, audits [not_null, unique]),
    reason_label (type VARCHAR),
  ),
);

WITH src AS (
  SELECT *
  FROM __source("edge__return_reasons")
),

final AS (
  SELECT
    s.reason_code,
    s.reason_label
  FROM src AS s
)

SELECT *
FROM final
