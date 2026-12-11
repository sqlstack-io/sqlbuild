# Nothing runs after a failure

`project/` chains three assets, `fetch_orders`, `clean_orders` and `stage_orders`, into the loader
`bucket_orders`, whose source `orders_from_bucket` reads. A second loader, `bucket_totals`, depends
on `bucket_orders`. Every node notes its name in the file `CALLS_FILE` names when it runs.

Setting `FAIL_FETCH` fails `fetch_orders`: no loader may run, and the model skips with `upstream
fetch_orders failed`, whether the build selects everything, the loader by name with its upstream,
or its source with its upstream. Setting `FAIL_LOAD` fails `bucket_orders` instead, which must skip
`bucket_totals`. Setting `SKIP_FETCH` soft-skips `fetch_orders` on a first run: the loads keep
nothing, so the model skips with `upstream bucket_orders was not run` and the build succeeds.

`round_trip/` replaces `fetch_orders` with one that reads the model `orders`, so the loader is a
warehouse round trip and its load waits on SQL; tests add `allow_warehouse_round_trips = true`.
`audited/` adds to the round trip the model `order_ids`, which reads nothing, and an audit reading
`bucket_orders`, `orders` and `order_ids`; neither model reads the other, so it runs at the end of
the build. When
`SKIP_FETCH` soft-skips the round trip on a first run, the table was never loaded, so the audit
skips with `reads bucket_orders, which was not built` instead of querying a missing table.

`every_kind/` puts one node of each kind that a build can run downstream of a failure: the model
`broken_model` fails at run time and the asset `broken_asset` raises. A model, a scalar and a table
function read the model, an asset and a check depend on it, and a loader and a files load depend on
the asset. None of them may run. The unit test of `after_model` reads its fixtures, so it still runs.

`join/` has the asset `combined_feed` read two assets, `first_feed` and `second_feed`. Setting
`FIRST_FEED` or `SECOND_FEED` to `fail` fails that asset and to `skip` soft-skips it;
`FIRST_FEED=fail_late` fails `first_feed` a second late. A failure skips `combined_feed` naming the
failure recorded first: `first_feed` when both fail one at a time, and `second_feed` when the feeds
run side by side and `first_feed` fails late.
One soft skip beside a success still runs it; two soft skips soft-skip it with `upstream first_feed
was not run`.
`FIRST_FEED=unrecordable` succeeds with a payload that can't be stored as JSON, so its result
can't be recorded: `first_feed` fails with `N012`, `combined_feed` skips naming it, and `second_feed`
still runs.

`read_side/` has the asset `order_snapshot` read the model `orders`, the asset `order_summary` read
`order_snapshot`, and the check `summary_check` read `order_summary`. Setting `FAIL_SNAPSHOT` fails
`order_snapshot`: `order_summary` skips with `upstream order_snapshot failed`, and the check fails
naming the same root rather than the asset between them. The model `broken_feed` fails ahead of
`orders`, so under `--fail-fast` `orders` never runs, and both assets skip with `upstream orders was
not run` rather than one naming the other.
