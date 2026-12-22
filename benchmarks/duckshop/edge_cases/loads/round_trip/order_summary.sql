MODEL (
  materialized table,
  description "The order the load read from the exported file"
);

select id from __source("orders_file")
