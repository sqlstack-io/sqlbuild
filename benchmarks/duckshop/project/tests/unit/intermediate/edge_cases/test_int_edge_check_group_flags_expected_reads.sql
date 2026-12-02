TEST (name "int_edge_check_group_flags__expected_rows_read_the_mocked_checks");

WITH __ref__stg_edge_amount_checks AS (
  SELECT
    v.check_id::VARCHAR AS check_id,
    v.group_code::VARCHAR AS group_code,
    v.narrow_key::NUMBER(18, 0) AS narrow_key,
    v.wide_key::NUMBER(38, 0) AS wide_key,
    v.key_text::VARCHAR AS key_text,
    v.amount::NUMBER(18, 2) AS amount,
    v.ratio::FLOAT AS ratio
  FROM VALUES
    ('AC-01', 'G-1', 7, 7, '101,7', 10.05, 0.1),
    ('AC-02', 'G-1', 12, 12, '2026-03-04', -0.55, 0.2),
    ('AC-03', 'G-2', 3, NULL, '7', 0.00, 0.3),
    ('AC-04', 'G-2', NULL, 40, NULL, NULL, NULL) AS v(check_id, group_code, narrow_key, wide_key, key_text, amount, ratio)
),

group_flags AS (
  SELECT
    v.group_code,
    v.is_unpaid_group
  FROM VALUES ('G-1', FALSE), ('G-2', TRUE) AS v(group_code, is_unpaid_group)
),

__expected__int_edge_check_group_flags AS (
  SELECT
    c.check_id,
    g.is_unpaid_group
  FROM __ref("stg_edge_amount_checks") AS c
  INNER JOIN group_flags AS g
    ON g.group_code = c.group_code
  WHERE c.check_id IN (
    SELECT a.check_id FROM __ref("stg_edge_amount_checks") AS a
  )
)
