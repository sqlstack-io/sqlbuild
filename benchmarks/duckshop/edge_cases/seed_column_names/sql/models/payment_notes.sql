MODEL (description "Each payment's authorization, note and reference, read back from the seed.", materialized table);

SELECT payment_id, "authorization" AS authorization_code, "order note" AS order_note, PaymentRef AS payment_ref
FROM __seed("payments")
