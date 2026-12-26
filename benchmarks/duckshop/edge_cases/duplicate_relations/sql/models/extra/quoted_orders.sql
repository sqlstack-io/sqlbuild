MODEL (description "Orders kept in the extra schema under the shared alias in quotes and mixed case, which DuckDB reads as the same table.", materialized table, schema extra, alias '"Shared_Orders"');

SELECT 5 AS order_id
