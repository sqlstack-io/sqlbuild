MODEL (description "Sales totals for every combination of region and product.");

SELECT region, product, SUM(amount) AS total
FROM __ref("sales")
GROUP BY CUBE (region, product)
