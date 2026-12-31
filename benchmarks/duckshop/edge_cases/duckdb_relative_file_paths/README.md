# DuckDB relative file paths resolve from the project

`orders_from_file` reads `files/orders.csv` with `read_csv`, and `orders_scanned` scans it as
`FROM 'files/orders.csv'`. A build started from another folder that holds its own `files/orders.csv`
still reads the project's file, whose only row says `project`.

`orders_matching_glob` filters with `GLOB ('*.csv')`, a pattern rather than a file, so it keeps the
row only while the pattern is left as written.
