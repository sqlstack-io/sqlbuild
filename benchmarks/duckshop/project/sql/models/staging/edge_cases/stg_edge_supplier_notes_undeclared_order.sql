MODEL (
  description """
    Supplier notes as a table selecting every column of a source that declares none, under an
    enforced contract that declares the load time first, so the created table follows the declared
    order although compile can't name the selected columns
  """,
  tags [edge_case],
  materialized table,
  contract enforced,
  columns (
    _loaded_at (type TIMESTAMP_NTZ, nullable false),
    note_id (type VARCHAR, nullable false, audits [not_null, unique]),
    supplier_code (type VARCHAR),
    note_text (type VARCHAR),
  ),
);

WITH final AS (
  SELECT *
  FROM __source("edge__supplier_notes_undeclared")
)

SELECT *
FROM final
