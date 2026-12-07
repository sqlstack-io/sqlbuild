MODEL (
  description 'Dependent totals with no rows yet, so the rate audit has too few rows to judge.',
  materialized table,
  audits [
    positive_amount_rate (
      condition "amount > 0",
      minimum_samples 2,
      thresholds (
        warn (below 100),
        error (below 99.9)
      )
    )
  ]
);
SELECT amount FROM __ref("broken_orders") WHERE amount < 0
