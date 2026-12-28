# A cursor floor through a full refresh

`appended_events`, `merged_events` and `replaced_events` read `order_events` with an integer cursor
and `cursor_start 25`, one per strategy: `append`, keyed `merge` and keyed `delete_insert`. None
filters its input by hand, so SQLBuild filters it on the cursor.

The floor holds on every build that creates the table: the first build and `--full-refresh` both
load only the events from 25 on, orders 3 and 4.

`resumed_events` is an `append` with `append_cursor_inclusive false`, which resumes after the
table's last event. The floor is inclusive there too: when `cursor_start` is raised above the
table's last event, the next build loads the event at the new floor.
