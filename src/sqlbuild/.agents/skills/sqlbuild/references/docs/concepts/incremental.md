<!-- generated-by: sqlbuild skills -->

# Incremental Models

> Cursor-based incremental strategies, microbatch execution, and backfill policies.

Online: https://sqlbuild.com/docs/concepts/incremental/

## Contents

- Strategies
- Full-refresh overrides
- Cursors
- Microbatch execution
- Replay on change

An incremental model processes only new or changed rows on each build instead of rebuilding the
whole table. Pick a strategy and a cursor column, and SQLBuild derives where to resume from the
target table itself—no separate checkpoint store needed (except
[concurrent microbatches](#concurrent-batches), which coordinate batches via
`_sqlbuild_microbatches`):

```sql
MODEL (
  description "Order activity per hour",
  materialized incremental,
  incremental_strategy delete_insert,
  cursor activity_hour,
  cursor_type timestamp,
  cursor_grain hour,
  unique_key [activity_hour],
);
```

## Strategies

### append

Inserts new rows without modifying existing data. With a cursor, SQLBuild starts from the target's
highest cursor value (without a cursor, every run inserts all query rows):

```sql
MODEL (
  description "One row per event",
  materialized incremental,
  incremental_strategy append,
  cursor created_at,
  cursor_type timestamp,
  cursor_grain second,
  append_cursor_inclusive true,
);

SELECT id, customer_id, created_at
FROM __source("raw_events")
```

- `append_cursor_inclusive` defaults to `true` (`>=`, avoiding missed late rows at the boundary);
  set `false` (`>`) when cursor values are strictly unique. Empty tables, and a `cursor_start`
  raised past the table's last cursor value, always use inclusive bounds.
- Writing a row at or past the window end fails with `R012` without writing rows
  ([Rows outside the window](#rows-outside-the-window)).
- A `unique_key` on an append model is used only for row matching in
  [diff](diff.md#row-matching) and [review](../cli/review.md).

### delete_insert

Deletes the rows replaced by the new delta, then inserts the delta. Requires `cursor`,
`unique_key`, or `replace_key`:

| Settings | Rows deleted before insert |
| --- | --- |
| `cursor` | Rows in the replay window |
| `unique_key` | Rows whose unique key appears in the delta (one row per key) |
| `replace_key` | All rows whose `replace_key` group appears in the delta (for multi-row groups like forecast versions; a `NULL` key part matches `NULL`; invalid with `unique_key` or microbatch) |
| `cursor` + `unique_key` or `replace_key` | Rows in the replay window plus rows whose key appears in the delta |
| `incremental_mode microbatch` | Rows in each batch's window ([Microbatch execution](#microbatch-execution)) |

```sql
MODEL (
  description "Forecast lines, several per forecast version",
  materialized incremental,
  incremental_strategy delete_insert,
  replace_key [forecast_version],
);

SELECT forecast_version, product_id, forecast_month, quantity
FROM __ref("stg_forecast_lines")
```

#### Rows outside the window

A cursor model without `unique_key`/`replace_key`—and every microbatch model—replaces only rows
inside the active window, so every row it outputs must have its cursor inside that window (and
non-null). Any row outside the window fails with `R012` without writing rows. Fix it by setting
`cursor` to the input's unchanged cursor column, or explicitly filtering the output:

```sql
SELECT order_id, shipped_at AS activity_at
FROM __ref("fact_orders")
WHERE ordered_at >= __cursor_start() AND ordered_at < __cursor_end()
  AND shipped_at >= __cursor_start() AND shipped_at < __cursor_end()
```

### merge

Upserts rows by `unique_key` (required)—matched rows update, unmatched rows insert, and rows that
repeat a key [fail unless `newest_by` picks one](repeated-keys.md). The cursor bounds which upstream rows are scanned:

```sql
MODEL (
  description "Customer lifetime totals",
  materialized incremental,
  incremental_strategy merge,
  unique_key [customer_id],
  cursor last_ordered_at,
  cursor_type timestamp,
  cursor_grain second,
  cursor_inputs (fact_orders ordered_at),
);

SELECT
  customer_id,
  MAX(ordered_at) AS last_ordered_at,
  COUNT(*) AS total_orders,
  SUM(line_total_cents) AS total_revenue_cents
FROM __ref("fact_orders")
GROUP BY customer_id
```

#### NULL keys

A merge matches rows by key equality, and a NULL key never matches. A row whose `unique_key` holds
a NULL in any column would be inserted again on every run, so a build that would write such rows
fails with `R014` before writing them. This covers a first build, a `--full-refresh` and each later
run. The message names each key column and how many rows hold a NULL there. On a microbatch model,
the first batch creates the table and keeps those rows, and later batches are checked. Fix it by
filtering out or `COALESCE`-ing the NULL keys in the model's output, or switch to `delete_insert`,
which replaces rows whose key holds a NULL.

## Full-refresh overrides

| Model setting | Normal build | With `--full-refresh` |
| --- | --- | --- |
| omitted | incremental | full refresh |
| `full_refresh false` | incremental | incremental |
| `full_refresh true` | full refresh | full refresh |

`full_refresh false` also blocks any indirect full rebuild (for example, a changed function under
`replay_on_change full`), failing `sqb plan` with `S203` rather than silently replaying history.
It still builds normally on a first run if the table does not exist yet (clone an existing table
first to avoid historical replay).

## Cursors

SQLBuild reads `MAX(cursor)` from the target and `MIN`/`MAX` from upstream inputs to compute the
half-open interval `[start, end)`:

| Field | Description |
| --- | --- |
| `cursor` | Output column tracking incremental position |
| `cursor_type` | `timestamp` or `integer` |
| `cursor_grain` | Time grain for timestamp cursors: `second`, `minute`, `hour`, `day`, `month`, `year` |
| `cursor_format` | [Date or timestamp stored as text](#dates-stored-as-text) |
| `cursor_start` | Lower-bound floor; never replays before this value |
| `cursor_inputs` | Map of upstream refs/sources to their cursor columns (required with multiple inputs; uses the minimum of their maxima so faster inputs do not outrun slower ones) |

### Dates stored as text

If `ds` holds text such as `2026-12-01`, set `cursor_type timestamp` and give the column's
`cursor_format`. Use the same format on the inputs and the output:

```sql
MODEL (
  description 'Daily orders.',
  materialized incremental,
  incremental_strategy delete_insert,
  cursor ds,
  cursor_type timestamp,
  cursor_grain day,
  cursor_format '%Y-%m-%d',
  cursor_inputs (orders ds)
);
SELECT o.order_id, o.ds FROM __ref("orders") AS o
```

For `--start-cursor 2026-12-01 --end-cursor 2026-12-03`, SQLBuild compares
`ds >= '2026-12-01' AND ds < '2026-12-04'` without casting `ds`. `__cursor_start()` and
`__cursor_end()` give the same text bounds.

The text must sort in time order. Choose a fixed-width, zero-padded format:

- Dates: `%Y-%m-%d`, `%Y%m%d` or `%Y/%m/%d`. Use `day`, `month` or `year` as the grain.
- Timestamps: `%Y-%m-%d %H:%M:%S`, `%Y-%m-%dT%H:%M:%S` or `%Y%m%d%H%M%S`.

You can also set `cursor_format` in `[defaults]` or `[path_defaults]`. Use staged table
promotion so SQLBuild can reject a malformed date in the staged rows before replacing the target.
SQLBuild refuses immediate promotion for these models.

### Rows with a NULL cursor

A build that creates the table, such as a first build or `--full-refresh`, loads the rows in its
window and also each filtered input's rows whose cursor is NULL. Later runs never pick up a row
whose cursor is NULL, and neither do microbatch models, `delete_insert` models without a
`unique_key` or `replace_key` (they replace rows by window), builds given an explicit cursor window
or a bounded backfill, or a model that filters with `__cursor_start()` and `__cursor_end()` itself.
Rebuild with `--full-refresh` to load rows a later run left out, unless the model sets
`full_refresh false`.

### Explicit cursor windows

Passing `--start-cursor-ts` / `--end-cursor-ts` (or `-int`, or `--start-cursor` / `--end-cursor`)
applies one window across selected cursor models, clamped per model to `cursor_start`. The window
includes its start. An end written as a date includes that whole day at every `cursor_grain`; an end
written with a time stops just before it, even when that splits a grain. An integer end is included,
as it is in a [loader's](python-nodes/loaders.md#loading-a-chosen-window) window:

- A window that would build nothing fails planning with `P001` before anything runs: an end before
  the start, or a time end equal to it. A date end on the start date covers that day, and an
  integer end equal to the start covers that value.
- A window starting before `cursor_start` clamps to `cursor_start` with a warning.
- A window that ends before `cursor_start`, or with a time exactly at it, skips that model
  (`window_before_cursor_start`). If every selected cursor model is skipped—or the window crosses
  `cursor_end`—planning fails with `P001`.
- A window that no selected node uses fails planning with `P001` before anything runs. A node uses
  it when it is a cursor model or a loader with `cursor_column`. This holds for local runs, ad-hoc
  runs on a server and backfills. A run that takes its window from another run runs in it whatever
  it selects: a job group's member, a retry or rerun, and a build that selects from a past run
  with `failed:`, `run:` or `skipped:`.

### Cursor inputs and empty inputs

- **Must read an input:** Cursor models (except `rolling_window` microbatch) must read at least
  one `__ref()`, `__source()`, or `__seed()` (`P011` otherwise).
- **Listed vs. unlisted inputs:** Only inputs listed in `cursor_inputs` bound the replay window;
  unlisted lookup/dimension tables are read in full and do not trigger rewrites outside the window.
- **Empty inputs:** Normal incremental runs succeed with `no input rows` and audit the existing
  table; partial empty inputs wait unless `cursor_watermark_mode any` is set; first builds and
  `--full-refresh` create an empty table; other full rebuilds fail rather than wiping an existing
  table. Unreadable cursor bounds fail planning with `S302`.

### Cursor bounds in model SQL

Use zero-argument intrinsics inside cursor incremental model SQL:

```sql
SELECT customer_id, ordered_at AS activity_hour
FROM __ref("fact_orders")
WHERE ordered_at >= __cursor_start()
  AND ordered_at < __cursor_end()
```

`__cursor_start()` (inclusive) and `__cursor_end()` (exclusive) reflect floors, lookback, replay
policy, and CLI overrides. A non-microbatch full build without CLI bounds or `cursor_start` spans
the type's full range (`(unbounded)` in `sqb plan`); with `cursor_start`, it and a first build run
from the floor to the inputs' current maximum, so set `cursor_start` before doing arithmetic on
`__cursor_start()`. In microbatch mode they resolve to each batch's bounds.

### Lookback

Extend the start of the replay window backwards to pick up late-arriving records:

```sql
MODEL (
  description "One row per event",
  materialized incremental,
  incremental_strategy delete_insert,
  cursor event_date,
  cursor_type timestamp,
  cursor_grain day,
  lookback 3d,
);
```

### Expected cursor caps

With the `cap` action, `cursor_future_max_distance` and `cursor_start_max_ahead` clamp a watermark
or start that runs too far ahead, and each cap is a warning. When a source routinely stamps rows a
little ahead, `cursor_future_warn_after` or `cursor_start_warn_after` keeps caps within that distance
as notes:

```sql
MODEL (
  materialized incremental,
  cursor event_at,
  cursor_type timestamp,
  cursor_future_max_distance 1d,
  cursor_future_action cap,
  cursor_future_warn_after 7d,
);
```

A watermark three days ahead is still capped to one day, and `sqb plan` lists it under Cursor caps
as a note. One nine days ahead is capped and warns.

## Microbatch execution

For large replay ranges, `incremental_mode microbatch` splits the window into fixed `batch_size`
chunks (duration strings like `1d`/`6h`/`1mo` for timestamps, or integers for integer cursors).
Each batch runs its own cycle—create delta, run delta audits, apply DML, clean up—so failures stop
cleanly and retries resume without reprocessing completed batches:

```sql
MODEL (
  description "Order activity per hour",
  materialized incremental,
  incremental_strategy delete_insert,
  cursor activity_hour,
  cursor_type timestamp,
  cursor_grain hour,
  incremental_mode microbatch,
  microbatch_strategy watermark,
  cursor_watermark_mode all,
  cursor_inputs (fact_orders (column ordered_at, roles [filter, watermark])),
  batch_size 1d,
);
```

| Strategy | Window source |
| --- | --- |
| `watermark` | Declared input availability (`roles` mark `filter`, `watermark`, or both; `cursor_watermark_mode all` uses the common minimum, `any` advances from any watermark input) |
| `rolling_window` | Invocation time: `lookback` periods before the current `cursor_grain` period plus the current period, so `lookback 0d` covers the current period alone (may read no inputs; first build / `--full-refresh` starts at `cursor_start` if set; a `lookback` without a unit, such as `"0"`, or no `lookback` unless `incremental_strategy` is `delete_insert` or `merge` and `batch_size` is set, fails the plan) |

### Loading only ended periods

Set `allow_partial_period false` on a `rolling_window` or `watermark` model to load each period
only after it ends in UTC. A daily model run at 14:00 UTC on 21 December then loads through the
end of 20 December and leaves 21 December for a later run:

```sql
MODEL (
  description "Daily order totals",
  materialized incremental,
  incremental_strategy delete_insert,
  cursor order_date,
  cursor_type timestamp,
  cursor_grain day,
  incremental_mode microbatch,
  microbatch_strategy rolling_window,
  lookback 2d,
  allow_partial_period false,
  batch_size 1d,
);
```

- On a `rolling_window` model, the window covers the last ended `cursor_grain` period and the
  `lookback` periods before it, so `lookback 0d` loads the last ended period alone.
- On a `watermark` model, which needs a timestamp cursor with `cursor_grain`, a run after missed
  days catches up every ended day, oldest first under `microbatch_limit` with `cap_from_start`.
- A first build or `--full-refresh` runs from `cursor_start` through the last ended period.
- A `cursor_start` inside the period in progress gives an empty window, and a first build
  creates an empty table, until that period ends.
- The default, `true`, also loads the period in progress.

### Concurrent batches

Sequential execution (`batch_concurrency = 1`, default) is stateless. To run `delete_insert`
batches in parallel (coordinated via `_sqlbuild_microbatches`), enable the project gate and set
`batch_concurrency` on the model:

```toml
# sqlbuild_project.toml
[settings]
microbatch_concurrency = true
```

```sql
MODEL (
  description "Order events",
  materialized incremental,
  incremental_strategy delete_insert,
  incremental_mode microbatch,
  microbatch_strategy watermark,
  batch_concurrency 4,
);
```

### Watermark batch limits

Guard against large catch-up ranges on a model with `microbatch_limit (max_batches 7, action cap_from_end)`:

| Action | Behavior when the resolved range exceeds `max_batches` |
| --- | --- |
| `error` | Fail before hooks or warehouse writes |
| `warn` | Warn and execute all batches |
| `cap_from_start` | Run the earliest `N` aligned batches (oldest-first catch-up) |
| `cap_from_end` | Run the latest `N` aligned batches ending at the watermark (keep latest current) |

Deferred batches are never marked complete; downstream watermark models fail closed if required
upstream intervals were deferred. Set a project-wide ceiling (`error` or `warn` only) under
`[microbatches.limits]` (`max_batches`, `action`), or override both for an intentional backfill
with `--max-microbatches N`.

### Mixed-grain chains

When a downstream microbatch model reads an upstream model with a coarser `cursor_grain` (such as
an hourly model reading a daily rollup), SQLBuild automatically aligns window edges and coarsens
`batch_size` to the coarsest participating grain.

## Replay on change

When a model's own SQL, called function, config, contract, or columns change, `replay_on_change`
controls how much history to reprocess (upstream changes never replay downstream models; see
[Replay decisions](planning/replay-decisions.md)):

| Value | Effect |
| --- | --- |
| `forward` (default) | Normal incremental delta from the cursor |
| `full` | Full table rebuild |
| `bounded-<duration>` | Replay the last window (e.g. `bounded-14d`, `bounded-24h`, `bounded-30m`) |

### on_schema_change

Controls how schema differences between the incremental delta and target table are handled:

| Value | Effect |
| --- | --- |
| `append_new_columns` (default) | Add new columns to the target table |
| `sync_all_columns` | Add, drop, and alter columns to match the delta |
| `ignore` | Ignore schema differences and continue |
| `fail` | Fail the build |

[Column migrations](models/column-migrations.md) rename warehouse columns in place
before `on_schema_change` runs so renamed columns keep their history.

#### Wider decimals

When new rows need more decimal digits than the target column holds, SQLBuild widens the column so
it holds both. A column stored as `DECIMAL(10,2)` that receives `DECIMAL(9,4)` values becomes
`DECIMAL(12,4)`, and its existing rows keep their values.

| Warehouse | How the column widens |
| --- | --- |
| Snowflake | `ALTER` in place when the scale stays the same; otherwise the table is rebuilt |
| Databricks | `ALTER` in place when the table sets `delta.enableTypeWidening`; otherwise the table is rebuilt |
| ClickHouse | `ALTER` in place; fails when the table's sorting, primary, partition or sampling key uses the column |
| SQL Server | `ALTER` in place; fails when an index other than a clustered columnstore index, a partition scheme, user statistics, a foreign key, a computed column or a schema-bound object uses the column |
| Other warehouses | `ALTER` in place |

A rebuild copies the table with the wider column and replaces it the way a table build does, so the
table keeps its grants, owner and comments; see
[Access on rebuilt tables](models/materializations.md#access-on-rebuilt-tables).
When the rebuild would drop something in the middle column below, the build fails with `R003`
before it replaces the table, and names each one:

| Warehouse | What refuses a rebuild | What a rebuild keeps |
| --- | --- | --- |
| Snowflake | Any policy, such as a masking, row access or storage lifecycle policy, and tags set on the table or its columns | Tags inherited from the schema or database |
| Databricks | Column masks, row filters, and table properties the model doesn't declare | Unity Catalog tags, and properties the model declares |

To get past an `R003` widening error, cast the column in the model to the type it should store, or
rebuild the table with `sqb build --full-refresh --select <model>` and reapply what it drops.

Details:

- Widening runs with every `on_schema_change` value except `fail`.
- A column whose type the model declares with
  [type enforcement](models/type-enforcement.md) never widens. With
  `append_new_columns`, the build fails instead.
- A widening that needs more than 38 digits fails with `R003`.
- On Snowflake, a rebuilt table has the default data retention and no search optimization. Set
  them again after the build.
