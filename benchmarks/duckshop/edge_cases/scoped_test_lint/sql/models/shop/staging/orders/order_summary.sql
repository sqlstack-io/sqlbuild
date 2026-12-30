MODEL (description "Order summary");
SELECT @py.maximum_quantity() AS quantity FROM __ref("order_input")
