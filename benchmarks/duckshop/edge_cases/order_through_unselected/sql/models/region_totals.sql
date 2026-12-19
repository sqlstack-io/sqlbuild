MODEL (description "Region totals from the view, which the orders audit gates.", materialized table);

SELECT r.region_id, o.amount FROM __ref("regions") AS r CROSS JOIN __ref("order_view") AS o
