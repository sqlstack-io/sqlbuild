MODEL (description 'Orders read from a path built by an expression.', materialized table);

SELECT order_id FROM read_csv('data/' || 'orders.csv')
