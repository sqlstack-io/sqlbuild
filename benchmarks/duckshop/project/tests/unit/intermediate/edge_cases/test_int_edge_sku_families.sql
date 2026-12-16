TEST (name "int_edge_sku_families__reads_each_line_family");

WITH __ref__stg_edge_basket_lines AS (
  SELECT
    v.line_id,
    v.basket_id,
    v.line_no::NUMBER(38, 0) AS line_no,
    v.sku,
    v.tag
  FROM VALUES
    ('BL-1', 'B-1', 1, 'toys-12', NULL),
    ('BL-2', 'B-1', 2, 'plain', 'gift') AS v(line_id, basket_id, line_no, sku, tag)
),

__expected__int_edge_sku_families AS (
  SELECT
    v.line_id,
    v.sku,
    v.sku_family
  FROM VALUES
    ('BL-1', 'toys-12', 'TOYS'),
    ('BL-2', 'plain', 'UNKNOWN') AS v(line_id, sku, sku_family)
)

SELECT 1
