MODEL (
  description "Order lines keyed by a composite primary key, with the order payload copied on.",
  materialized table,
  columns (
    order_id (description "The order."),
    line_no (description "The line."),
  ),
  keys (primary [order_id, line_no]),
);

SELECT
  l.order_id,
  l.line_no,
  o.payload AS order_payload
FROM __ref("order_lines") l
JOIN __ref("orders") o ON o.order_id = l.order_id
