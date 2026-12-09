MODEL (
  description """
    Supplier notes as a table whose enforced contract declares the load time first, while the query
    selects it last, and spells the supplier code in another case, so the created table follows the
    declared column order and spelling
  """,
  tags [edge_case],
  materialized table,
  contract enforced,
  columns (
    _loaded_at (type TIMESTAMP_NTZ, nullable false),
    note_id (type VARCHAR, nullable false, audits [not_null, unique]),
    Supplier_Code (type VARCHAR),
    note_text (type VARCHAR),
  ),
);

WITH notes AS (
  SELECT *
  FROM __ref("stg_edge_supplier_notes_contracted")
),

final AS (
  SELECT
    n.note_id,
    n.supplier_code,
    n.note_text,
    n._loaded_at
  FROM notes AS n
)

SELECT *
FROM final
