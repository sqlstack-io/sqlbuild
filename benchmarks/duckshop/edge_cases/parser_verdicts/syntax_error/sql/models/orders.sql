MODEL (description 'The orders model.');

SELECT o.order_id
FROM (SELECT 1 AS order_id) AS o
WHERE AND o.order_id = 1
