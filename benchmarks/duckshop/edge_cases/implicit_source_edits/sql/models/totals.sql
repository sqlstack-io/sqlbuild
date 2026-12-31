MODEL (description "All order identifiers");
SELECT id FROM __ref("orders")
UNION ALL SELECT id FROM __source("shop__orders")
