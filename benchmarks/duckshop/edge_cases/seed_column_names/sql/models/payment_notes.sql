MODEL (description "Each payment's authorization, note, reference and stage, read back from the seed.", materialized table);

SELECT
  payment_id,
  "authorization" AS authorization_code,
  "order note" AS order_note,
  PaymentRef AS payment_ref,
  Étape AS stage
FROM __seed("payments")
