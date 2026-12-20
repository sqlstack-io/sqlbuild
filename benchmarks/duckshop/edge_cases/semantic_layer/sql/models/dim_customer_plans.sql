MODEL (
  description 'Version history of each customer plan.',
  materialized snapshot,
  unique_key [customer_id],
  snapshot_strategy timestamp,
  updated_at updated_at,
  columns (
    customer_id (type INTEGER, nullable false),
    plan_tier (type VARCHAR),
    updated_at (type TIMESTAMP, nullable false),
  ),
  semantic (
    dimensions [plan_tier],
  ),
);

SELECT customer_id, plan_tier, updated_at
FROM __seed("raw_customer_plans")
