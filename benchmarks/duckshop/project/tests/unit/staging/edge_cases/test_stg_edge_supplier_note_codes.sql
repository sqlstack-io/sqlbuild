TEST (name "stg_edge_supplier_note_codes__counts_declared_notes_per_supplier_code");

WITH __source__edge__supplier_notes_undeclared AS (
  SELECT
    v.note_id::VARCHAR AS note_id,
    v.supplier_code::VARCHAR AS supplier_code,
    v.note_text::VARCHAR AS note_text
  FROM VALUES
    ('SN-1', 'SUP-PINTAIL', 'Restock teal decoys'),
    ('SN-2', 'SUP-PINTAIL', 'Bath ducks ship in pairs'),
    ('SN-3', NULL, 'Check the eider stock') AS v(note_id, supplier_code, note_text)
),

__source__edge__supplier_notes AS (
  SELECT
    v.note_id::VARCHAR AS note_id,
    v.supplier_code::VARCHAR AS supplier_code,
    v.note_text::VARCHAR AS note_text
  FROM VALUES
    ('SN-1', 'SUP-PINTAIL', 'Restock teal decoys'),
    ('SN-3', NULL, 'Check the eider stock') AS v(note_id, supplier_code, note_text)
),

__expected__stg_edge_supplier_note_codes AS (
  SELECT
    'SUP-PINTAIL' AS supplier_code,
    1 AS note_count
  UNION ALL
  SELECT
    CAST(NULL AS VARCHAR) AS supplier_code,
    1 AS note_count
)
