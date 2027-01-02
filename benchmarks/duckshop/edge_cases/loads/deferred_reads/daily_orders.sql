MODEL (
  description "Lake orders by the day they were placed, built a day at a time as the lake fills.",
  materialized incremental,
  incremental_strategy delete_insert,
  incremental_mode microbatch,
  microbatch_strategy watermark,
  cursor_watermark_mode all,
  cursor ordered_at,
  cursor_type timestamp,
  cursor_grain day,
  cursor_inputs (lake__orders (column ordered_at, roles [filter, watermark])),
  batch_size 1d
);

SELECT id, amount, ordered_at
FROM __source("lake__orders")
