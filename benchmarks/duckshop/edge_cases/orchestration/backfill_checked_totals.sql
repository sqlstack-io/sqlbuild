MODEL (
  description 'Order totals with no cursor, which fail until every order flag reads as a number.',
  materialized table,
);
SELECT sum(o.amount) AS total, max(CAST(f.flag AS INTEGER)) AS flag
FROM __ref("orders") AS o
CROSS JOIN __source("order_flags") AS f
