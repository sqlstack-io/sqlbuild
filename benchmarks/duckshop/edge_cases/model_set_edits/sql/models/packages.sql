MODEL (
  description "Package identifiers",
  database orders,
  schema reports,
  columns (package_id (type INTEGER, audits [not_null]))
);
SELECT 7 AS package_id
