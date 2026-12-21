MODEL (
  description 'One row per postal address.',
  materialized table,
  columns (
    address_id (type BIGINT, key primary),
    city (type VARCHAR),
    postcode_area (type VARCHAR),
    country (type VARCHAR),
  ),
  semantic (
    dimensions [city, postcode_area, country],
  ),
);

SELECT *
FROM __seed("raw_addresses")
