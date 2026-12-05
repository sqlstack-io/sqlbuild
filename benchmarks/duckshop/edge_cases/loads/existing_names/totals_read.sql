MODEL (
  materialized view,
  description "Order totals as downstream models read them"
);

select id, "X_RETURN_RATE:MEAN" as return_rate from __source("order_totals")
