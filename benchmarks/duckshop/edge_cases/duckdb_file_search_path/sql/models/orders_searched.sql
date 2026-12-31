MODEL (description 'Orders read from a file DuckDB finds on its file_search_path.', materialized table);

SELECT order_id, origin FROM read_csv('orders.csv')
