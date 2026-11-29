MODEL (
  materialized view,
  description "Order names the load fills"
);

select id, name from __source("shop__orders")
