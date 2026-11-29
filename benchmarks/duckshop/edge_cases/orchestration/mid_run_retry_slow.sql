MODEL (description 'A slow independent model that keeps its run going after a sibling fails.', materialized table);
SELECT sum(sin(value)) AS total
FROM range(300000000) t(value)
