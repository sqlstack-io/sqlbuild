# DuckDB date arithmetic

`day_before` joins `days` to itself on `yesterday.event_date = today.event_date - INTERVAL 1 DAY`.
In DuckDB, `DATE - INTERVAL` is a TIMESTAMP, and DuckDB compares a DATE with a TIMESTAMP by
casting the DATE, so the comparison is valid and the join finds no earlier day.

`next_year` calls DuckDB's `date_add(event_date, INTERVAL 1 YEAR)`, which takes a date and an
interval and returns a TIMESTAMP. It is not the `dateadd(part, number, date)` of other engines.

Both models compile and build: `day_before` holds `2024-01-02` with no previous amount, and
`next_year` holds `2025-01-02 00:00:00`.
