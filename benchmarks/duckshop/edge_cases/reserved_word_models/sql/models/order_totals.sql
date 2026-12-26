MODEL (
  description 'Each order with its amount, read through the reserved names.',
  materialized table,
);

SELECT d.id, s.amount
FROM __ref("order") AS d
JOIN __ref("select") AS s ON s.id = d.id
JOIN __ref("orders") AS o ON o.id = d.id
