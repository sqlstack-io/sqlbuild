MODEL (
  description 'A table with no cursor over payments, built after a member loads them in the window.',
  materialized table,
);
SELECT sum(payment_seq) AS payment_total FROM __source("raw_payments")
