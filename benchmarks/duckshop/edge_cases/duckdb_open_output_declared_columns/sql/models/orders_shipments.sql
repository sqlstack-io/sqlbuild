MODEL (
  description "Orders with their shipment as a struct.",
  materialized table,
  columns (
    id (type INTEGER, description "Order id."),
    shipment (type 'STRUCT(carrier VARCHAR, weight INTEGER)', description "Shipment."),
    amount (type INTEGER, description "Amount."),
  )
);

SELECT
  1 AS id,
  {'carrier': 'parcel', 'weight': 2}::STRUCT(carrier VARCHAR, weight INTEGER) AS shipment,
  10 AS amount
