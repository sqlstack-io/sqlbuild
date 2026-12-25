# A merge that filters its cursor by hand

`latest_orders` is a keyed merge with an integer cursor that filters its input itself, with
`updated_at > __cursor_start()`, instead of declaring `cursor_inputs`. Later runs read only updates
after the largest `updated_at` the table holds.

A build that creates the table, the first build or `--full-refresh`, reads from the start, so every
order loads whichever comparison the filter uses. Tests build it once, and again with `>=` and with
no filter, and expect all three orders each time.
