MODEL (description 'Orders scanned from the project file.', materialized table);

SELECT order_id, origin FROM 'files/orders.csv'
