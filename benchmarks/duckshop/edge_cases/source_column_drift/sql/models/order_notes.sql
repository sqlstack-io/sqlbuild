MODEL (description 'Order notes.', materialized table);
SELECT order_id, note FROM __source("edge_order_notes")
