MODEL (
  description 'One row per sales region.',
  materialized table,
  columns (
    region_id (type BIGINT, key primary),
    region_name (type VARCHAR),
    country (type VARCHAR),
  ),
  semantic (
    dimensions [region_name, country],
  ),
);

SELECT *
FROM __seed("raw_regions")
