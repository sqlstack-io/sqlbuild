MACRO (description "Quantity, capped", arguments (quantity INTEGER), returns INTEGER);
LEAST(@quantity, @const("order_quantity_max"))
