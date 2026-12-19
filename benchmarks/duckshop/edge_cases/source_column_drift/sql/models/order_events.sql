MODEL (description 'Order event channels.', materialized table);
SELECT order_id, channel FROM __source("edge_order_events")
