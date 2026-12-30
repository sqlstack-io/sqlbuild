MODEL (
  description "Every column of a named query, selected with COLUMNS(*).",
  materialized table,
  columns (id (description "Order id."), amount (description "Amount."))
);

WITH picked AS (SELECT id, amount FROM __ref("orders_shipments"))
SELECT COLUMNS(*) FROM picked
