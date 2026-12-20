# A source table that loses or gains a column

`sql/sources/raw.yml` declares three raw tables: `edge_orders` with an enforced contract,
`edge_order_notes` with declared columns but no contract, and `edge_order_events` with no declared
columns. A model reads each one; `order_rows` selects every `edge_orders` column, and
`order_row_labels` reads `label` through it.

Tests build the project once, then change tables in the warehouse and build again:

- dropping a declared column fails planning once with `S401`, naming the source and the column,
  whether or not the source enforces its contract. Binding errors in the models that read the
  source, directly or through another model, are left out;
- a binding error in a model that doesn't read the drifted source, such as `order_events` after
  `channel` is dropped from its open source, is still reported beside the `S401`;
- adding columns to `edge_orders`, which enforces its contract, warns once with `S406`, naming
  every undeclared column, in plan text, plan JSON and the build, and the build still passes;
- adding a column to `edge_order_notes`, which has no contract, changes nothing.
