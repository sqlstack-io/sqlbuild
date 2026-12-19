# A source table that loses or gains a column

`sql/sources/raw.yml` declares two raw tables: `edge_orders` with an enforced contract and
`edge_order_notes` without one. Each has a model that reads every declared column.

Tests build the project once, then change a table in the warehouse and build again:

- dropping a declared column fails planning once with `S401`, naming the source and the column,
  whether or not the source enforces its contract;
- adding a column the source does not declare changes nothing, and the build passes.
