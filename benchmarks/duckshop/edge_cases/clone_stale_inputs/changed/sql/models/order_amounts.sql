MODEL (description "Reads a column the cloned orders table does not have yet.", materialized view);

SELECT order_id, amount FROM __ref("orders")
