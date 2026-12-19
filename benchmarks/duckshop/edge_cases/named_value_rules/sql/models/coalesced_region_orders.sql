MODEL (
  description "Orders whose region, or the home region standing in for a missing one, is a written string.",
  constants (_home_region "north"),
);

SELECT order_id
FROM __ref("orders")
WHERE COALESCE(region, @const("_home_region")) = 'south'
  AND region IN (UPPER(@const("_home_region")), 'north')
