AUDIT (name "orders_have_customers", severity error);

SELECT o.order_id
FROM __ref("orders") AS o
LEFT JOIN __ref("customers") AS c ON o.customer_id = c.customer_id
WHERE c.customer_id IS NULL
