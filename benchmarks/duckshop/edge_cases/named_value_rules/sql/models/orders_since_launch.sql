MODEL (
  description "Orders placed on or after a launch date written into a CTE.",
);

WITH launched AS (
  SELECT order_id
  FROM __ref("orders")
  WHERE ordered_on >= '2025-01-01'
)

SELECT order_id FROM launched
