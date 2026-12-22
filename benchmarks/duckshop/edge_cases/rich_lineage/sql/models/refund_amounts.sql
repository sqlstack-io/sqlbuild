MODEL (description "Refunded amounts, whose CASE condition reads refund_id.");

WITH refunds AS (
  SELECT refund_id, CASE WHEN refund_id > 0 THEN amount ELSE 0 END AS refunded
  FROM __source("raw_refunds")
)
SELECT refund_id, refunded FROM refunds
