AUDIT ();

SELECT b.order_id
FROM __source("bucket_orders") AS b
LEFT JOIN __ref("orders") AS o ON o.order_id = b.order_id
LEFT JOIN __ref("order_ids") AS i ON i.order_id = b.order_id
WHERE o.order_id IS NULL OR i.order_id IS NULL
