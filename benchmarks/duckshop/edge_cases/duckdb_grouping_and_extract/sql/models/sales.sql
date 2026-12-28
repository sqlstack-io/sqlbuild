MODEL (description "One row per sale with its region, product, date and amount.");

SELECT 'north' AS region, 'tea' AS product, DATE '2024-03-01' AS sale_date, 10 AS amount
UNION ALL
SELECT 'north', 'cake', DATE '2025-03-01', 20
UNION ALL
SELECT 'south', 'tea', DATE '2025-04-01', 30
