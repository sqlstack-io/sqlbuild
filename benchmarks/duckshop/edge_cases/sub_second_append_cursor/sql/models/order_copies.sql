MODEL (description "Orders copied in the same run as the append that reads them.", materialized table);

SELECT id, ordered_at FROM __source("raw_orders")
