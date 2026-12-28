TEST (name "edge_next_two_quantities__adds_two");

WITH input_values AS (
  SELECT
    v.quantity
  FROM VALUES
    (0),
    (5),
    (-3),
    (NULL) AS v(quantity)
),

__udf_actual__ AS (
  SELECT
    i.quantity,
    __udf("edge_next_two_quantities")(i.quantity) AS next_two
  FROM input_values AS i
),

__udf_expected__ AS (
  SELECT
    v.quantity::INTEGER AS quantity,
    v.next_two::INTEGER AS next_two
  FROM VALUES
    (0, 2),
    (5, 7),
    (-3, -1),
    (NULL, NULL) AS v(quantity, next_two)
)
