MODEL (description 'Staged orders; the test edits it so it runs for a change of its own.', materialized table);
SELECT order_id, region FROM __seed("raw_orders")
