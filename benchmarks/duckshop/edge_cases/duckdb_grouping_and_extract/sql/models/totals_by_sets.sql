MODEL (description "Sales totals by region, by product and overall.");

SELECT region, product, SUM(amount) AS total
FROM __ref("sales")
GROUP BY GROUPING SETS ((region), (product), ())
