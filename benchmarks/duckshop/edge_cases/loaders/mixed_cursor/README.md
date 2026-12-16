# A cursor window over a loader without a cursor

`raw_orders.py` is a `replace` loader with no `cursor_column`: it loads every order in the JSON
file `ORDERS_FILE` names. `daily_orders.sql` is a daily `delete_insert` model over it whose
`cursor_inputs` read `ordered_at`. `raw_payments.py` is a `delete_insert` loader on cursor
`paid_at` with three payments, one a day from 2026-01-01, that notes each window it reads in the
file `WINDOWS_FILE` names; `sources.yml` declares both sources.

A build with `--start-cursor 2026-01-02 --end-cursor 2026-01-02` must load `raw_orders`
unbounded, with every order the file holds, while the window bounds `raw_payments` and
`daily_orders`. An end written as a date includes that day: the model replaces only 2 January and
keeps the rows it built for 1 and 3 January, and `raw_payments` reads from the start of 2 January
to the start of 3 January. With `--end-cursor 2026-01-02T12:00:00` both stop at noon on 2 January,
so the daily model still leaves 3 January alone. Tests write new order IDs to the file between
builds, so the IDs show which rows each build wrote. The plan names the loader `unbounded`.
`sqb load` with the same window still refuses `raw_orders`, since the window would bound nothing
it loads, and `sqb load --select raw_payments` reads the same window as the build.
