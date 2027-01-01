# Deferred reads of a load's table

`lake.yml` declares a files load, `lake`, over a `lake` connection, filling the source
`lake__orders`. `own_schema.yml` is the same load writing into its own `destination_schema`, and
`renamed.yml` reads the load's table through a source named `orders` with `table: lake__orders`.
`loader.yml` and `loader.py` fill the same source with a `@loader` instead. `order_totals.sql` is a
view over the source, `order_ids.sql` appends rows by an integer cursor, and `daily_orders.sql`
builds a day at a time up to the source's watermark, so their plans read cursor bounds from the
source.

Tests copy these files into a DuckDB project with a `dev` target whose `defer_sources_to` names
`prod`. Built with `--no-load`, or with `auto_load_sources = false`, dev must read prod's table in
the schema the load writes there (its `destination_schema`, then prod's `loader_schema`, then
prod's `schema`), read cursor bounds from that same table, and never list the lake's files or need
its credentials. A dev build that runs the load still writes into dev's own schema. Without
deferral, the first build of `order_ids.sql` runs the load before reading its cursor bounds, as it
does for a `@loader` source.
