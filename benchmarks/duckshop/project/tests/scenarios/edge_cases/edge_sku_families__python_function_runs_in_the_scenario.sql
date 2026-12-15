SCENARIO (
  description """
    A model calling a project Python function gets the function's answers in a scenario: a hyphen
    splits the family, a SKU without one and a missing SKU are UNKNOWN
  """,
  tags ["edge_case"],
);

WITH __ref__stg_edge_basket_lines AS (
  SELECT
    v.line_id,
    v.basket_id,
    v.line_no::NUMBER(38, 0) AS line_no,
    v.sku,
    v.tag
  FROM VALUES
    ('BL-1', 'B-1', 1, 'bath-0042', 'gift'),
    ('BL-2', 'B-1', 2, 'GARDEN-7-XL', NULL),
    ('BL-3', 'B-2', 1, 'loose', 'sale'),
    ('BL-4', 'B-2', 2, NULL, NULL) AS v(line_id, basket_id, line_no, sku, tag)
),

__expected__int_edge_sku_families AS (
  SELECT
    v.line_id,
    v.sku,
    v.sku_family
  FROM VALUES
    ('BL-1', 'bath-0042', 'BATH'),
    ('BL-2', 'GARDEN-7-XL', 'GARDEN'),
    ('BL-3', 'loose', 'UNKNOWN'),
    ('BL-4', NULL, 'UNKNOWN') AS v(line_id, sku, sku_family)
)

SELECT 1
