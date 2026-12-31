# DuckDB's file_search_path keeps relative file paths as written

The connection sets DuckDB's `file_search_path` to `files`, so DuckDB finds `orders.csv` there.
SQLBuild leaves the relative paths as written: `orders_searched` reads `read_csv('orders.csv')`, and
`orders_searched_built` builds the same path with `||`, which compiles without `P030` here.
