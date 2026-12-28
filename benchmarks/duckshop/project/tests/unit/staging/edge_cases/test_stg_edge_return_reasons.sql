TEST (name "stg_edge_return_reasons__reads_the_nested_source_file");

WITH __source__edge__return_reasons AS (
  SELECT
    v.reason_code::VARCHAR AS reason_code,
    v.reason_label::VARCHAR AS reason_label
  FROM VALUES
    ('DAMAGED', 'Arrived damaged'),
    ('LATE', 'Arrived late') AS v(reason_code, reason_label)
),

__expected__stg_edge_return_reasons AS (
  SELECT
    v.reason_code::VARCHAR AS reason_code,
    v.reason_label::VARCHAR AS reason_label
  FROM VALUES
    ('DAMAGED', 'Arrived damaged'),
    ('LATE', 'Arrived late') AS v(reason_code, reason_label)
)
