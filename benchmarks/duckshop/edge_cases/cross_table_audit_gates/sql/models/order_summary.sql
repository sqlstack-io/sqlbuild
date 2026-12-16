MODEL (description 'How many orders there are.', materialized table);

SELECT COUNT(*) AS order_count
FROM __ref("orders")
