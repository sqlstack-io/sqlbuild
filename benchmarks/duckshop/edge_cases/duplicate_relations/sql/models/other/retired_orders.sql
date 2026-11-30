MODEL (description "Retired orders on the shared alias, disabled, so no build writes them.", materialized table, schema other, alias shared_orders, enabled false);

SELECT 3 AS order_id
