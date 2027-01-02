MODEL (description 'The lateral_query model.');

SELECT o.order_id, n.next_order_id
FROM __ref("orders") AS o
CROSS JOIN LATERAL (SELECT o.order_id + 1 AS next_order_id) AS n
