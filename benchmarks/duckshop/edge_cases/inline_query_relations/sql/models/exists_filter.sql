MODEL (description 'The exists_filter model.');

SELECT o.order_id
FROM __ref("orders") AS o
WHERE EXISTS (
  SELECT 1
  FROM (SELECT order_id FROM __ref("lines")) AS l
  WHERE l.order_id = o.order_id
)
