MODEL (
  description "Order lines with a composite primary key, a column foreign key and a composite foreign key whose authored audit the key reuses",
  tags [edge_case],
  materialized table,
  columns (
    order_id (type INTEGER),
    line_number (type INTEGER),
    customer_id (type INTEGER, references (to __ref("rpt_edge_layout_blocks"), field "customer_id")),
    coupon_order_id (type INTEGER),
  ),
  keys (
    primary [order_id, line_number],
    foreign [
      (columns [coupon_order_id, customer_id], to __ref("rpt_edge_layout_blocks"), fields [order_id, customer_id]),
    ],
  ),
  audits [
    unique_combination (columns [order_id, line_number], severity warn),
  ],
);

WITH final AS (
  SELECT
    order_id,
    line_number,
    customer_id,
    CASE WHEN line_number = 1 THEN order_id END AS coupon_order_id
  FROM __ref("rpt_edge_layout_blocks")
  CROSS JOIN (SELECT 1 AS line_number UNION ALL SELECT 2) AS lines
)

SELECT order_id, line_number, customer_id, coupon_order_id
FROM final
