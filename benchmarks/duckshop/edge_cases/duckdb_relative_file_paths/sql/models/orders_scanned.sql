MODEL (description 'Orders scanned from the project file.', materialized table);

SELECT order_id, origin FROM 'data/orders.csv'
