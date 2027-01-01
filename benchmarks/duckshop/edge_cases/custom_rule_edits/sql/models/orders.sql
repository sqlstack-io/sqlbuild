MODEL (description "Orders", database orders, schema reports);
SELECT 1 AS id, '@@ENV:ORDER_REGION' AS region
