MODEL (
  description "Staged refunds, appended by load batch.",
  materialized incremental,
  incremental_strategy append,
  cursor load_id,
  cursor_type integer,
  columns (refund_id (audits [refund_below_limit])),
);
SELECT refund_id, load_id FROM __source("raw_refunds")
