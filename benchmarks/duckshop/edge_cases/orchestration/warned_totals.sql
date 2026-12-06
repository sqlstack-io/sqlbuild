MODEL (
  description 'Dependent totals, whose amounts are not reviewed yet.',
  materialized table,
  columns (amount (audits [accepted_values (values [0], severity warn)]))
);
SELECT amount FROM __ref("broken_orders")
