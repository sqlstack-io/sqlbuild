MODEL (description "Total amount over every order.", materialized view);

SELECT COUNT(*) AS orders, SUM(amount_cents) AS amount_cents FROM __ref("latest_order_amounts")
