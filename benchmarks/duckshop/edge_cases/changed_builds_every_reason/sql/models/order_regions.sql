MODEL (description 'Orders by region; the first build leaves it out, so it is never built.', materialized table);
SELECT region, COUNT(*) AS order_count FROM __seed("raw_orders") GROUP BY region
