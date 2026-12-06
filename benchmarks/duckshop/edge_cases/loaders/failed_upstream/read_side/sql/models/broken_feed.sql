MODEL (description "A model that fails at run time, ahead of orders.", materialized table);

SELECT CAST('not a number' AS INTEGER) AS id
