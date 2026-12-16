MODEL (description 'Orders with the customer who placed them.', materialized table);

SELECT 1 AS order_id, 10 AS customer_id
UNION ALL
SELECT 2 AS order_id, 99 AS customer_id
