MODEL (description "Staged customers.", materialized table, audit_factories [customer_quality]);
SELECT customer_id FROM __source("raw_customers")
