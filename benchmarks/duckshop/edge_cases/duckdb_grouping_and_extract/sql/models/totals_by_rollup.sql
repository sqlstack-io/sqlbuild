MODEL (description "Sales totals by region and product, then by region, then overall.");

SELECT region, product, SUM(amount) AS total
FROM __ref("sales")
GROUP BY ROLLUP (region, product)
