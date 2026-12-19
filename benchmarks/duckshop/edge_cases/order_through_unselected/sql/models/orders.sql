MODEL (description "Orders over a long synthetic scan, so a reader started beside them finishes first.", materialized table);

SELECT count(*) + 1 AS amount FROM range(200000000) AS t(i) WHERE i % 7 = 0
