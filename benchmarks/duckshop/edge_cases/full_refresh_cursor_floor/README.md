# A cursor floor through a full refresh

`appended_events`, `merged_events` and `replaced_events` read `order_events` with an integer cursor
and `cursor_start 25`, one per strategy: `append`, keyed `merge` and keyed `delete_insert`. None
filters its input by hand, so SQLBuild filters it on the cursor.

The floor holds on every build that creates the table: the first build and `--full-refresh` both
load only the events from 25 on, orders 3 and 4.
