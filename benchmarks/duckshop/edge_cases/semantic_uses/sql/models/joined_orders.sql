MODEL (description "Orders read through a CTE's qualified star, with a comma after a join.");

WITH order_rows AS (
    SELECT o.*
    FROM __source("raw_orders") AS o
    JOIN __source("raw_customers") AS c ON o.customer_id = c.customer_id
)
SELECT r.order_id, c.region
FROM order_rows AS r
JOIN __source("raw_customers") AS c ON r.customer_id = c.customer_id, __source("raw_orders") AS p
WHERE region = 'north' AND p.status = r.status
