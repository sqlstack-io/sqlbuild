MODEL (description "Orders whose alias each target sets through a variable, so only that target's own compile knows its relation.", materialized table, schema other, alias "${target_orders_alias}");

SELECT 4 AS order_id
