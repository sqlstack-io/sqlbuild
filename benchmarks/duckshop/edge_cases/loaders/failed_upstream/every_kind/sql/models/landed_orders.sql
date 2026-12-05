MODEL (description "Order names the files load lands.", materialized table);

SELECT id FROM __source("shop__orders")
