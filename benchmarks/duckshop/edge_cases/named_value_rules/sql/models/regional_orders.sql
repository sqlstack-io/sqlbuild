MODEL (
  description "Orders from two named regions, kept in the second branch of a union.",
);

SELECT order_id FROM __ref("orders") WHERE note = 'gift'
UNION ALL
SELECT order_id FROM __ref("orders") WHERE region IN ('north', 'south')
