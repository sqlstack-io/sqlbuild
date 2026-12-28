MODEL (
  description 'A scheduled model whose implicit scalar-function writer must be claimed.',
  tags [edge_case],
  materialized table,
  columns (
    quantity (type INTEGER, nullable false, audits [not_null]),
    quantity_after_two_steps (type INTEGER, nullable false),
    quantity_after_two_step_function (type INTEGER, nullable false),
  ),
);

WITH final AS (
  SELECT
    __udf("edge_next_quantity")(q.quantity) AS quantity,
    -- A call nested in another call's arguments resolves with them.
    __udf("edge_next_quantity")(__udf("edge_next_quantity")(q.quantity)) AS quantity_after_two_steps,
    -- A function that calls another function.
    __udf("edge_next_two_quantities")(q.quantity) AS quantity_after_two_step_function
  FROM __seed("edge_quantity_steps") AS q
)

SELECT *
FROM final
