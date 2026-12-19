MODEL (description "Orders, passed on by a view a build selecting orders and order_totals leaves out.", materialized view);

SELECT amount FROM __ref("orders")
