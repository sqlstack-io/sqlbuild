# DuckDB declared columns over an output compile cannot list

`orders_opened` opens a typed struct with `UNNEST` between two columns, and `orders_named` selects
`COLUMNS(*)` from a named query, so compile cannot list either table's output columns in full.
Declared columns are checked against the inferred output (`check_declared_columns`, the default).

Compile reports no declared column as missing, every model builds, and each described column of
both tables carries its comment.
