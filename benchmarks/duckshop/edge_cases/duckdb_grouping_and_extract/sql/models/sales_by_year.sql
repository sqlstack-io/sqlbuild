MODEL (description "Sales totals by the year of the sale.");

SELECT EXTRACT(year FROM sale_date) AS sale_year, SUM(amount) AS total
FROM __ref("sales")
GROUP BY EXTRACT(year FROM sale_date)
