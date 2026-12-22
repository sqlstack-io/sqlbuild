MODEL (description "Order amounts cast inside a CTE and selected unchanged.");

WITH typed AS (
  SELECT order_id, CAST(amount AS DECIMAL(12, 2)) AS amount
  FROM __source("raw_orders")
)
SELECT order_id, amount FROM typed
