MODEL (description 'Order count; runs only because stg_orders runs.', materialized table);
SELECT COUNT(*) AS order_count FROM __ref("stg_orders")
