MODEL (
  description "Orders placed before a cutover written as a string cast to a timestamp.",
);

SELECT order_id
FROM __ref("orders")
WHERE ordered_at < '2025-02-01 00:00:00 +00:00'::TIMESTAMP_TZ
