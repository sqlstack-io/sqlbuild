MODEL (description 'The in_filter model.');

SELECT o.order_id
FROM __ref("orders") AS o
WHERE o.order_id IN (SELECT l.order_id FROM (SELECT order_id FROM __ref("lines")) AS l)
