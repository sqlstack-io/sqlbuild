MODEL (
  description "A table over the seed, rebuilt unchanged by every build after the first.",
  materialized table,
);

SELECT status, COUNT(*) AS orders FROM __seed("order_statuses") GROUP BY status
