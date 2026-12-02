MODEL (description "Appended orders per customer, downstream of the append log.", materialized table);
SELECT customer_id, count(*) AS appended FROM __ref("order_log") GROUP BY customer_id
