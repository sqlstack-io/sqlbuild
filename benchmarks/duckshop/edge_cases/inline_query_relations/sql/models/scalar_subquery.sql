MODEL (description 'The scalar_subquery model.');

SELECT
  o.order_id,
  (SELECT max(l.line_id) FROM (SELECT order_id, line_id FROM __ref("lines")) AS l WHERE l.order_id = o.order_id) AS last_line_id
FROM __ref("orders") AS o
