MODEL (
  description "Orders compared through named values while the same text appears in a comment and the select list.",
  constants (_home_region "north", _launch_date constant(type date, value "2025-01-01")),
);

-- Counted from the launch on '2025-01-01'.
SELECT order_id, 'north' AS home_label
FROM __ref("orders")
WHERE region = @const("_home_region") AND ordered_on >= @const("_launch_date")
