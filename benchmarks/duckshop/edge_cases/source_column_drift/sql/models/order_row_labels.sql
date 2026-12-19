MODEL (description 'Order labels read through order_rows.', materialized table);
SELECT order_id, label FROM __ref("order_rows")
