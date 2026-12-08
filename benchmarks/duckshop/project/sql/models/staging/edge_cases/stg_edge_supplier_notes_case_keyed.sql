MODEL (
  description """
    Supplier notes merged by a unique key written in lower case while the enforced contract spells
    it in another case, so the key resolves as the warehouse resolves names and a rebuilt project
    plans the existing table without a schema change
  """,
  tags [edge_case],
  materialized incremental,
  incremental_strategy merge,
  unique_key note_id,
  contract enforced,
  columns (
    Note_ID (type VARCHAR, nullable false, audits [not_null, unique]),
    supplier_code (type VARCHAR),
    note_text (type VARCHAR),
    _loaded_at (type TIMESTAMP_NTZ, nullable false),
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
