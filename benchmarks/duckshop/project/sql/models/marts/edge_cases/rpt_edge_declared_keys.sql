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
    composite_unique (columns [order_id, line_number], severity warn),
  ],
);

WITH first_lines AS (
  SELECT
    blocks.order_id,
    1::INTEGER AS line_number,
    blocks.customer_id,
    blocks.order_id AS coupon_order_id
  FROM __ref("rpt_edge_layout_blocks") AS blocks
),

second_lines AS (
  SELECT
    blocks.order_id,
    2::INTEGER AS line_number,
    blocks.customer_id,
    NULL::INTEGER AS coupon_order_id
  FROM __ref("rpt_edge_layout_blocks") AS blocks
),

final AS (
  SELECT
    first_lines.order_id,
    first_lines.line_number,
    first_lines.customer_id,
    first_lines.coupon_order_id
  FROM first_lines
  UNION ALL
  SELECT
    second_lines.order_id,
    second_lines.line_number,
    second_lines.customer_id,
    second_lines.coupon_order_id
  FROM second_lines
)

SELECT
  final.order_id,
  final.line_number,
  final.customer_id,
  final.coupon_order_id
FROM final
