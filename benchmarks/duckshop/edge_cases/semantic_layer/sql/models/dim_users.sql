MODEL (
  description 'One row per marketplace user.',
  materialized table,
  columns (
    user_id (type INTEGER, key primary),
    country (type VARCHAR),
    signed_up_at (type TIMESTAMP),
  ),
  semantic (
    default_time_dimension signed_up_at (granularity day),
    dimensions [country],
    metrics (
      user_count (agg count, expr user_id),
    ),
  ),
);

SELECT *
FROM __seed("raw_users")
