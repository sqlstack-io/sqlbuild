MODEL (description "Orders kept in the other schema under the same alias, so a target with one literal schema writes both to one relation.", materialized table, schema other, alias shared_orders);

SELECT 2 AS order_id
