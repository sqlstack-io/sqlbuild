MODEL (description "Two views above the older orders table, so the clone skips it too.", materialized view);

SELECT order_id FROM __ref("order_amounts")
