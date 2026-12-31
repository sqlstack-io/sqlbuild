MODEL (description "Order totals", database orders, schema reports);
SELECT id + 1 AS total FROM __ref("orders") WHERE id = NULL
