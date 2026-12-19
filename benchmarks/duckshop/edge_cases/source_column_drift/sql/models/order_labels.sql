MODEL (description 'Order labels.', materialized table);
SELECT order_id, label FROM __source("edge_orders")
