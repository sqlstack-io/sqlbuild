MODEL (description 'The derived_table model.');

SELECT a.order_id
FROM (SELECT order_id FROM __ref("orders")) AS a
