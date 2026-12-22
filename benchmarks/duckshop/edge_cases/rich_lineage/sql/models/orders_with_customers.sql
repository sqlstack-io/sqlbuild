MODEL (description "Each order with its customer's name; o.* expands only the orders.");

SELECT o.*, c.customer_name
FROM __source("raw_orders") AS o
JOIN __source("raw_customers") AS c ON o.customer_id = c.customer_id
