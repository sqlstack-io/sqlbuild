MODEL (
  description 'One row per physical store.',
  materialized table,
  columns (
    store_id (type BIGINT, key primary),
    region_id (type BIGINT, references (to __ref("regions"), field "region_id")),
    store_format (type VARCHAR),
    opened_at (type DATE),
  ),
  semantic (
    dimensions (
      store_format (description "flagship, standard or outlet"),
      opened_at (description "The day the store opened."),
    ),
  ),
);

SELECT *
FROM __seed("raw_stores")
