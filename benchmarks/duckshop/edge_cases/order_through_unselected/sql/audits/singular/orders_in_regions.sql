AUDIT (name "orders_in_regions", severity error);

SELECT o.amount
FROM __ref("order_view") AS o
CROSS JOIN __ref("regions") AS r
WHERE o.amount < 0
