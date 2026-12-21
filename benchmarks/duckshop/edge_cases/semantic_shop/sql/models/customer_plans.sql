MODEL (
  description 'Each version of a customer''s plan, valid from when it changed until the next change.',
  materialized snapshot,
  unique_key [customer_id],
  snapshot_strategy timestamp,
  updated_at changed_at,
  observed_at loaded_at,
  historical_input changes,
  columns (
    customer_id (type BIGINT, nullable false),
    plan_tier (type VARCHAR),
    changed_at (type TIMESTAMP, nullable false),
    loaded_at (type TIMESTAMP, nullable false),
  ),
  semantic (
    dimensions (
      plan_tier (description "free, plus or pro at the time of the event"),
    ),
  ),
);

-- The billing system exports every plan version with the time it took effect.
SELECT customer_id, plan_tier, valid_from AS changed_at, valid_from AS loaded_at
FROM __seed("raw_customer_plans")
