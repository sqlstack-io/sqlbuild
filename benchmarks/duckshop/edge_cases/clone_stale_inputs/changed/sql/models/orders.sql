MODEL (description "Orders the origin built before amount was added; a clone copies this older table.", materialized table);

SELECT 1 AS order_id, 25 AS amount
