MODEL (description "Orders from the bucket.", materialized table);

SELECT order_id FROM __source("bucket_orders")
