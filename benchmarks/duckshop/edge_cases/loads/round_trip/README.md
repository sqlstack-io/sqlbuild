# A load fed by Python that reads SQL

With `allow_warehouse_round_trips = true`, a build runs SQL, then the Python that reads it, then the
files load that Python produces, then the SQL that reads the load. `prepare_orders.sql` holds one
order id. `export_orders.py` reads it and writes `outbox/orders.csv`; `publish_orders.py` moves that
file into `ready/`, the folder `landed_orders.yml` loads, and `order_summary.sql` reads the load.
`export_ready_orders.py` is the same export writing straight into `ready/`, for a load that depends
on the exporter directly. `failing_export_orders.py` fails before exporting, so the load and
`order_summary` must skip and leave the previous file unread. `ready_orders.py` and `ready_orders.yml` are a loader
that runs after the export, for a load that depends on a round-trip loader. Tests copy these files into a DuckDB
project whose landing folder sits beside the project directory and starts empty.
