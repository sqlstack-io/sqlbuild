MODEL (
  description "The shipment struct opened between two columns with UNNEST.",
  materialized table,
  columns (
    id (description "Order id."),
    carrier (description "Shipment carrier."),
    weight (description "Shipment weight."),
    amount (description "Amount."),
  )
);

SELECT id, UNNEST(shipment), amount FROM __ref("orders_shipments")
