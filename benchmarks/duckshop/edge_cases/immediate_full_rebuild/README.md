# A full rebuild over a live table under immediate promotion

`sqlbuild_project.toml` sets `table_promotion_mode = "immediate"`. `latest_order_amounts` is a
keyed merge on `order_id` with `replay_on_change full`, so a change to its query rebuilds the
whole table. The view `order_amount_totals` reads it.

A first `sqb build` loads two orders. Tests then add a second row for order 2 to
`sql/seeds/order_amounts.csv`, change the model's query and build again. The rebuild repeats a
key, so it fails with `R018`. Although promotion is immediate, a build that replaces an existing
incremental table is checked in a staging table first, so the refusal leaves the first build's
rows in `latest_order_amounts` and the view still reads them.
