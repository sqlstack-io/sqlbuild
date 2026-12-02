MODEL (
  description "Payments, typed",
  columns (
    payment_id (type BIGINT),
    order_id (type BIGINT),
    amount_minor (type BIGINT),
  ),
);

SELECT payment_id, order_id, amount_minor FROM __source("raw_payments")
