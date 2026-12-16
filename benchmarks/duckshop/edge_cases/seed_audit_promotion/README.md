# A seed whose new rows fail its audits

`sql/seeds/waffle_types.csv` holds two waffle types. `waffle_types.yml` audits the seed with
`unique` on `waffle_type_id` and `expression_is_true` on `price_cents >= 0`, both at `error`
severity, through the generic audit in `sql/audits/generic/`.

A first `sqb build` loads both rows. Tests then rewrite the CSV, for example with a duplicate
`waffle_type_id`, and build again. With staged promotion, the default, the seed loads into a
staging table and is audited there, so a failing `error` audit fails the seed with `R006`, reports
`target table not replaced` and leaves the first build's rows in `waffle_types`. Passing rows, and
rows that only fail a `warn` audit, replace the table.
