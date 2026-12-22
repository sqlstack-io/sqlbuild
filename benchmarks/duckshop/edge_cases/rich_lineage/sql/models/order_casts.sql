MODEL (description "Order columns cast straight and after arithmetic.");

SELECT
  order_id,
  CAST(customer_id AS DOUBLE) AS customer_number,
  CAST(amount + customer_id AS DOUBLE) AS amount_with_customer
FROM __source("raw_orders")
