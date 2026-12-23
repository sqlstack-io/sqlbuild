MODEL (description "The first order in each region, joined with USING and filtered by QUALIFY.");

SELECT order_id, region
FROM __source("raw_orders")
JOIN __source("raw_customers") USING (customer_id)
WHERE amount > 1
QUALIFY ROW_NUMBER() OVER (PARTITION BY region ORDER BY order_id) = 1
