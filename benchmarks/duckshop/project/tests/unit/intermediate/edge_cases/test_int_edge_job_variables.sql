TEST (name "int_edge_job_variables__reads_both_project_variables");

WITH __ref__stg_edge_basket_lines AS (
  SELECT
    v.line_id,
    v.basket_id,
    v.line_no::NUMBER(38, 0) AS line_no,
    v.sku,
    v.tag
  FROM VALUES
    ('BL-01', 'B-1', 1, 'MALLARD-01', 'bath'),
    ('BL-02', 'B-1', 2, 'TEAL-02', NULL) AS v(line_id, basket_id, line_no, sku, tag)
),

__expected__int_edge_job_variables AS (
  SELECT
    'BL-01' AS line_id,
    'USD' AS currency,
    'C000001' AS customer_id
  UNION ALL
  SELECT
    'BL-02' AS line_id,
    'USD' AS currency,
    'C000001' AS customer_id
)

SELECT 1
