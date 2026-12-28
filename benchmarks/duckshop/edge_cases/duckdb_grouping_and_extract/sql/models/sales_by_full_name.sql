MODEL (description "Each sale's region, read through a column named by schema, table and column.");

SELECT main.sales.region, main.sales.amount
FROM __ref("sales")
