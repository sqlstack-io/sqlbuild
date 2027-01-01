MODEL (description 'The joined_derived_table model.');

SELECT o.order_id, l.line_id
FROM __ref("orders") AS o
JOIN (SELECT order_id, line_id FROM __ref("lines")) AS l ON l.order_id = o.order_id
