TEST (name "int_edge_basket_longest_baskets__orders_by_the_aggregate_output_name");

WITH __ref__stg_edge_basket_lines AS (
  SELECT
    v.line_id,
    v.basket_id,
    v.line_no::NUMBER(38, 0) AS line_no,
    v.sku,
    v.tag
  FROM VALUES
    ('BL-01', 'B-1', 1, 'MALLARD-01', 'bath'),
    ('BL-02', 'B-1', 2, 'TEAL-02', 'gift'),
    ('BL-03', 'B-1', 3, 'EIDER-03', 'bath'),
    ('BL-04', 'B-2', 9, 'PINTAIL-04', 'garden'),
    ('BL-05', 'B-3', 1, 'MERGANSER-05', 'pond'),
    ('BL-06', 'B-3', 2, 'TEAL-02', NULL),
    ('BL-07', 'B-4', 4, 'EIDER-03', 'gift'),
    ('BL-08', 'B-4', 5, 'MALLARD-01', 'bath') AS v(line_id, basket_id, line_no, sku, tag)
),

__expected__int_edge_basket_longest_baskets AS (
  SELECT
    'B-2' AS basket_id,
    9 AS line_no
  UNION ALL
  SELECT
    'B-4' AS basket_id,
    5 AS line_no
)
