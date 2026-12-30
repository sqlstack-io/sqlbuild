# DuckDB column comments when compile knows only part of the columns

`orders_columns` selects `COLUMNS(*)` from a named query and `orders_struct` opens a struct into its
fields with a top-level `UNNEST`, so compile cannot list either table's output columns in full.
Declared columns are not checked against the inferred output (`check_declared_columns = false`).

Every model builds, and both tables carry a comment on each described column, `a` and `b`, after the
first build and after an unchanged rebuild.
