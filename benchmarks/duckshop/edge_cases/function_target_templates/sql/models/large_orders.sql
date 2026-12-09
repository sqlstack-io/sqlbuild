MODEL (description "Large orders, flagged by a function under the same target template.");

SELECT __udf("is_large_order")(150) AS is_large
