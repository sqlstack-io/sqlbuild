MODEL (
  materialized view,
  description "One row: how many orders the lake holds and what they add up to."
);

SELECT count(*) AS order_count, sum(amount) AS total_amount
FROM __source("lake__orders")
