MODEL (
  description "Orders, typed",
  columns (
    order_id (type BIGINT),
    customer_id (type BIGINT),
    amount_minor (type BIGINT),
  ),
);

SELECT order_id, customer_id, amount_minor FROM __source("raw_orders")
