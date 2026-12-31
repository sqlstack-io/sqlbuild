TEST (name "order_summary__maximum");

WITH __ref__order_input AS (SELECT 1 AS order_id),
__expected__order_summary AS (SELECT @py.maximum_quantity() AS quantity)
SELECT 1
