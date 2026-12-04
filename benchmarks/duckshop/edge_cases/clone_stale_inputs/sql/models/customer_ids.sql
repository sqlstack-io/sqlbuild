MODEL (description "A view over an unchanged table, which the clone recreates as usual.", materialized view);

SELECT customer_id FROM __ref("customers")
