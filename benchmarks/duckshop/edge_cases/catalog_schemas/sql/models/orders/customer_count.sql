MODEL (description "Customers counted from a source in a schema named like the database.", materialized table, schema orders);

SELECT count(*) AS customers
FROM __source("shop_customers")
