MODEL (
  description "Orders compared only with computed dates, function arguments, empty text and constants.",
  constants (
    _launch_date constant(type date, value "2025-01-01"),
    _home_region "north",
  ),
);

SELECT order_id
FROM __ref("orders")
WHERE ordered_on >= DATEADD('day', -7, CURRENT_DATE())
  AND DATE_TRUNC('month', ordered_on) = DATE_TRUNC('month', CURRENT_DATE())
  AND ordered_on >= @const("_launch_date")
  AND region = @const("_home_region")
  AND note <> ''
