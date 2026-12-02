TEST (name "stg_edge_supplier_notes_contracted__passes_every_source_column_through");

WITH __source__edge__supplier_notes AS (
  SELECT
    v.note_id::VARCHAR AS note_id,
    v.supplier_code::VARCHAR AS supplier_code,
    v.note_text::VARCHAR AS note_text,
    v._loaded_at::TIMESTAMP_NTZ AS _loaded_at
  FROM VALUES
    ('SN-1', 'SUP-PINTAIL', 'Restock teal decoys', '2026-03-06 00:00:00'),
    ('SN-2', NULL, NULL, '2026-03-06 00:00:00') AS v(note_id, supplier_code, note_text, _loaded_at)
),

__expected__stg_edge_supplier_notes_contracted AS (
  SELECT
    'SN-1' AS note_id,
    'SUP-PINTAIL' AS supplier_code,
    'Restock teal decoys' AS note_text,
    '2026-03-06 00:00:00'::TIMESTAMP_NTZ AS _loaded_at
  UNION ALL
  SELECT
    'SN-2' AS note_id,
    CAST(NULL AS VARCHAR) AS supplier_code,
    CAST(NULL AS VARCHAR) AS note_text,
    '2026-03-06 00:00:00'::TIMESTAMP_NTZ AS _loaded_at
)
