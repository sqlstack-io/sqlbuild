# Loading into a table another tool made

`existing.sql` is the table an earlier tool made in the `raw` schema: its name and columns stored in
upper case, one of them quoted with a colon (`"X_RETURN_RATE:MEAN"`). `order_totals.py` is the
`@loader` that takes it over, yielding the columns as its source spells them (`x_return_rate:mean`,
`refund_share_P`) plus a new one. `order_totals.yml` declares the managed source with the quoted
column as the warehouse stores it, and `totals_read.sql` reads that column downstream. A correct
load appends into `ORDER_TOTALS` under its stored names and adds only the new column, in
snake_case. Tests copy these files into a DuckDB project and run the existing table first.
