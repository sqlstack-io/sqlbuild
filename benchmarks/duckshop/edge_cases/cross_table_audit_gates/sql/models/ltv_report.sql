MODEL (description 'Customers with at least one order.', materialized table);

SELECT customer_id, order_count
FROM __ref("customer_ltv")
WHERE order_count > 0
