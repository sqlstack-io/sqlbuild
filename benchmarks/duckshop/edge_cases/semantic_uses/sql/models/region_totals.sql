MODEL (description "Open order totals per region; the status filter sits inside a CTE.");

WITH open_orders AS (
    SELECT order_id, customer_id, amount
    FROM __source("raw_orders")
    WHERE status = 'open'
)
SELECT
    c.region,
    SUM(o.amount) AS total,
    ROW_NUMBER() OVER (PARTITION BY c.region ORDER BY SUM(o.amount)) AS region_rank
FROM open_orders AS o
JOIN __source("raw_customers") AS c ON o.customer_id = c.customer_id
GROUP BY c.region
HAVING SUM(o.amount) > 0
ORDER BY c.region
