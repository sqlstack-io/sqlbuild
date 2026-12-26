MODEL (
  description 'Each large order with its replaced amount, read through both quoted names.',
  materialized table,
);

SELECT l.id, r.amount
FROM __ref("large_orders") AS l
JOIN __ref("replaced_orders") AS r ON r.id = l.id
