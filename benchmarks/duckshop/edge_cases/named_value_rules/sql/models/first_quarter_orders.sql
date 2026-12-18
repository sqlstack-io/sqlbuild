MODEL (
  description "Orders in a fixed first quarter, filtered inside a derived table.",
);

SELECT q.order_id
FROM (
  SELECT order_id
  FROM __ref("orders")
  WHERE ordered_on BETWEEN DATE '2025-01-01' AND '2025-03-31'
) AS q
