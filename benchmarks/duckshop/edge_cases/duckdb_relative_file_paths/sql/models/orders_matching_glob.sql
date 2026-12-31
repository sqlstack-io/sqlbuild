MODEL (description 'Orders whose file name matches a bracketed GLOB pattern, which stays a pattern.', materialized table);

SELECT order_id, origin FROM 'files/orders.csv' WHERE 'orders.csv' GLOB ('*.csv')
