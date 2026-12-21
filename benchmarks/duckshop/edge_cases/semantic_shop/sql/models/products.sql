MODEL (
  description 'One row per product.',
  materialized table,
  columns (
    product_id (type BIGINT, key primary),
    category (type VARCHAR),
    brand (type VARCHAR),
    unit_cost (type DECIMAL(12, 2)),
    launched_at (type DATE),
  ),
  semantic (
    dimensions [category, brand, launched_at],
  ),
);

SELECT *
FROM __seed("raw_products")
