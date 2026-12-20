MODEL (
  description 'One row per trade between two users.',
  materialized table,
  columns (
    trade_id (type INTEGER, key primary),
    buyer_id (type INTEGER, references (to __ref("dim_users"), field "user_id")),
    seller_id (type INTEGER, references (to __ref("dim_users"), field "user_id")),
    traded_at (type TIMESTAMP),
    amount (type DECIMAL(18, 2)),
  ),
  semantic (
    entities (
      buyer (column buyer_id),
      seller (column seller_id),
    ),
    default_time_dimension traded_at (granularity day),
    metrics (
      total_volume (agg sum, expr amount),
    ),
  ),
);

SELECT *
FROM __seed("raw_trades")
