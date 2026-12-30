TEST (mode macro, name "cap_quantity__caps");

WITH input_values AS (SELECT 500 AS quantity),
__macro_actual__ AS (
  SELECT @sql.cap_quantity(quantity) AS capped, @const("order_quantity_max") AS maximum,
         @enum("order_status").PLACED AS phase, @py.maximum_quantity() AS upper_limit
  FROM input_values
),
__macro_expected__ AS (SELECT 100 AS capped, 100 AS maximum, 'PLACED' AS phase, 100 AS upper_limit)
SELECT 1
