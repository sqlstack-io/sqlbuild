MODEL (
  description 'One row per line of an order.',
  materialized table,
  columns (
    order_id (type BIGINT, references (to __ref("orders"), field "order_id")),
    line_number (type INTEGER),
    product_id (type BIGINT, references (to __ref("products"), field "product_id")),
    ordered_at (type TIMESTAMP),
    quantity (type INTEGER),
    unit_price (type DECIMAL(12, 2)),
    line_amount (type DECIMAL(12, 2)),
  ),
  keys (
    primary [order_id, line_number],
  ),
  semantic (
    default_time_dimension ordered_at (granularity day),
    metrics (
      units_sold (agg sum, expr quantity),
      item_revenue (agg sum, expr line_amount),
      distinct_products_sold (agg count_distinct, expr product_id),
      average_unit_price (expr "item_revenue / units_sold"),
    ),
  ),
);

SELECT *
FROM __seed("raw_order_items")
