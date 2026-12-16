MODEL (description 'Orders per known customer.', materialized table);

SELECT c.customer_id, COUNT(o.order_id) AS order_count
FROM __ref("customers") AS c
LEFT JOIN __ref("orders") AS o ON o.customer_id = c.customer_id
GROUP BY c.customer_id
