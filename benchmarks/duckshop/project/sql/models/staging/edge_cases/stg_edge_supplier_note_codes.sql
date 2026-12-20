MODEL (
  description """
    One row per supplier code with its note count, joining the notes of a source that declares no
    columns to the declared notes under other names and grouping by the bare supplier code, which
    only the source without columns can hold
  """,
  tags [edge_case],
  columns (
    supplier_code (type VARCHAR),
    note_count (type NUMBER(18, 0), nullable false, audits [not_null]),
  ),
);

WITH declared AS (
  SELECT d.note_id AS declared_note_id
  FROM __source("edge__supplier_notes") AS d
),

grouped AS (
  SELECT
    n.supplier_code,
    COUNT(k.declared_note_id) AS note_count
  FROM __source("edge__supplier_notes_undeclared") AS n
  INNER JOIN declared AS k ON k.declared_note_id = n.note_id
  GROUP BY supplier_code
),

final AS (
  SELECT
    g.supplier_code::VARCHAR AS supplier_code,
    g.note_count::NUMBER(18, 0) AS note_count
  FROM grouped AS g
)

SELECT *
FROM final
