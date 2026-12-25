MODEL (description "Each order's amount, rebuilt in full when its query changes.",
  materialized incremental,
  incremental_strategy merge,
  unique_key [order_id],
  replay_on_change full,
);

SELECT order_id, updated_at, amount_cents FROM __seed("order_amounts")
