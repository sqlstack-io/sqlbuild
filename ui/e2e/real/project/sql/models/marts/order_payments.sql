MODEL (
  description "Each order with its payment",
  columns (
    order_id (type BIGINT),
    amount_minor (type BIGINT),
    payment_id (type BIGINT),
  ),
);

SELECT o.order_id, o.amount_minor, p.payment_id
FROM __ref("stg_orders") AS o
LEFT JOIN __ref("stg_payments") AS p USING (order_id)
