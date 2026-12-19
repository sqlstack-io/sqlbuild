MODEL (description "Order totals, read through the view, so they wait for orders in the same build.", materialized table);

SELECT amount FROM __ref("order_view")
