MODEL (description 'Orders read from the project file with read_csv.', materialized table);

SELECT order_id, origin FROM read_csv('files/orders.csv')
