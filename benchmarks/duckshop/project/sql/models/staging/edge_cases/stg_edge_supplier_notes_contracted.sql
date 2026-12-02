MODEL (
  description """
    Every supplier note column, cast to its declared type, as a view whose enforced contract covers
    a source that has none: the created view's columns, with the lengths and precisions the
    warehouse reports, are checked against the contract
  """,
  tags [edge_case],
  contract enforced,
  columns (
    note_id (type VARCHAR, nullable false, audits [not_null, unique]),
    supplier_code (type VARCHAR),
    note_text (type VARCHAR),
    _loaded_at (type TIMESTAMP_NTZ, nullable false),
  ),
);

WITH src AS (
  SELECT *
  FROM __source("edge__supplier_notes")
),

final AS (
  SELECT
    s.note_id::VARCHAR AS note_id,
    s.supplier_code::VARCHAR AS supplier_code,
    s.note_text::VARCHAR AS note_text,
    s._loaded_at::TIMESTAMP_NTZ AS _loaded_at
  FROM src AS s
)

SELECT *
FROM final
