<!-- generated-by: sqlbuild skills -->

# Model sinks

> Declare where a model's table is delivered on each target, checked when the project compiles.

Online: https://sqlbuild.com/docs/concepts/models/sinks/

## Contents

- Declaring a sink on a target
- Listing a model's sinks
- Planning sinks
- Building sinks
- When a column's type changes
- ClickHouse tables another tool made
- DuckDB sinks
- Which targets need the sink
- Dynamic models
- What compile checks

A sink delivers a model's table to a destination SQLLoad writes to, such as a ClickHouse database
that serves dashboards, or a DuckDB file. You declare each sink per target in the project file and
list the sinks a model uses in its `MODEL` header; `sqb compile` checks them.

`sqb plan` shows the sinks a build will deliver, and `sqb build` delivers them through SQLLoad.

```toml
# sqlbuild_project.toml
[connections.clickhouse_prod]
kind = "clickhouse"
host = "serving.example.com"
user = "loader"
password = "${ENV:CLICKHOUSE_PASSWORD}"

[targets.prod.sinks.serving]
connection = "clickhouse_prod"
loader_schema = "default"

[targets.ci.sinks.serving]
enabled = false
```

```sql
MODEL (
  materialized table,
  sinks ((to serving, table orders_summary, write_strategy replace)),
);

SELECT customer_id, COUNT(*) AS orders FROM __ref("orders") GROUP BY customer_id
```

## Declaring a sink on a target

`[targets.<target>.sinks.<sink>]` takes SQLLoad's target keys, such as `connection`,
`loader_schema` and `naming`. `connection` names a connection SQLLoad signs in to; it can't be a
connection a target, catalog, loader or Recall uses.

`sqlbuild_local.toml` can set or override a target's sink, the same way as other target keys.
Its keys are added to the project file's. Its `enabled`, when it sets one, decides whether the
sink is on; otherwise setting any SQLLoad key there switches the sink on, even when
`sqlbuild_project.toml` sets `enabled = false` for it.

Set `enabled = false`, and no other key, to switch a sink off on a target. A model with that sink
still builds on that target; its table is never delivered there.

## Listing a model's sinks

`sinks` lists one entry per sink. `to` names the sink, `table` names the destination table (the
model's name by default), `targets` and `full_refresh` are SQLBuild's, and every other key is one
of SQLLoad's table and write keys, such as `write_strategy` or `unique_key`. Each entry sets
`write_strategy`, since SQLLoad doesn't choose one; compile refuses an entry without it:

```sql
MODEL (
  sinks (
    (to serving, table orders_summary, write_strategy replace),
    (to archive, table orders_archive, write_strategy append),
  ),
);
```

`full_refresh` says whether the model's full refresh reloads the destination too. It is `true` by
default. Set `full_refresh false` to keep a sink's normal write when its model is rebuilt from
scratch, for example to keep merging into a table other systems also write to:

```sql
MODEL (sinks ((to crm, table orders, write_strategy merge, unique_key [order_id], cursor_column updated_at, full_refresh false)));
```

## Planning sinks

A sink delivers when the build builds its model, whatever selected the model, or when you select
the sink itself, as `sink:<model>.<sink>`; see [selectors](../selectors.md#sink). A sink
selected alone delivers from the model's existing table. `sqb plan` lists each selected sink under
its model:

```text
Sinks (2)
├── orders               sink serving
└── orders               sink crm · not on this target (only prod)
```

| Line | Meaning |
| --- | --- |
| `sink serving` | Delivers the table this build builds. |
| `sink serving · from the existing table` | Delivers the table already in the warehouse. |
| `sink serving · reload (full refresh)` | The model's full refresh reloads the destination from every row. |
| `sink crm · not reloaded (full_refresh false)` | The full refresh doesn't reach this sink; it keeps its write. |
| `sink serving · disabled on ci` | The target sets `enabled = false`; nothing is delivered. |
| `sink serving · not on this target (only prod)` | The entry's `targets` leaves out this target. |
| `sink serving · skipped: orders wasn't built (disabled)` | The plan skips the selected model, so nothing is delivered. |

`sqb plan --json` lists the same sinks under `sinks`, each with its `action` and `reload`.

A full `replace` into an existing ClickHouse table also lists what it drops there, because the
model no longer has a column; see [ClickHouse tables another tool made](#clickhouse-tables-another-tool-made).

## Building sinks

`sqb build` delivers each selected sink after its model, and lists it with the rows it wrote and
where it wrote them:

```text
  1/2  table     orders               OK     0.04s
  2/2  sink      orders.serving       OK     0.04s  rows=1  to clickhouse_prod.default.orders
```

The sink reads the model's table through the build's warehouse connection and SQLLoad writes it
to the destination with the entry's `write_strategy`. When the model has a full refresh, the sink
reloads the destination from every row, unless its entry sets `full_refresh false`.

A full refresh reloads a Postgres sink in place: SQLLoad empties and refills the table, so its
grants, indexes and dependent views stay, and the sink's connection needs `DELETE` on it. Set
`full_refresh false` on the sink to keep its normal write instead.

A model with no rows doesn't empty its destination: a `replace`, a full refresh or a cursor
`delete_insert` whose read is empty fails before it writes anything, while the destination holds
rows it would remove. Set `allow_empty true` on the sink's entry when an empty model is real.

A sink's entry can also set SQLLoad's [checks](https://sqlload.io/docs/concepts/checks/) on the
rows it delivers, such as a key that must not repeat or how many rows a `replace` may lose:

```sql
MODEL (sinks ((to serving, table orders, write_strategy replace, checks (unique [order_id], max_row_drop "20%"))));
```

A failed check fails the sink with SQLLoad's message, such as
`checks.unique failed: 1 value of (order_id) appears in more than one row, such as (4); nothing was published`,
and nothing from the failed commit reaches the destination. A `replace` commits once, so its
destination keeps the rows it held; `append`, `merge` and `delete_insert` commit batch by batch, so
batches before the failing one stay, as
[SQLLoad describes](https://sqlload.io/docs/concepts/checks/#when-a-check-fails).

`sqb plan` and `sqb build` check, before any node runs, that the sink's connection can write its
destination, as they [check loads](../python-nodes/loaders.md#checked-before-the-run).
A new table needs `CREATE` on its schema. On an existing table, the sink needs what SQLLoad's
writer runs on it:

| Destination | Write | Needs |
| --- | --- | --- |
| PostgreSQL | `append` | `INSERT` |
| PostgreSQL | `replace` | `INSERT`, `DELETE` |
| PostgreSQL | `merge` | `INSERT`, `UPDATE`, `SELECT` |
| PostgreSQL | `delete_insert` | `INSERT`, `DELETE`, `SELECT` |
| PostgreSQL | a reload, whatever its `write_strategy` | `INSERT`, `DELETE` |
| Snowflake | `append` | `INSERT` |
| Snowflake | `replace`, or a reload | Ownership of the table |

Outside a reload, a sink that sets `cursor_column` also needs `SELECT`, since it reads the
destination's latest cursor value. A Snowflake `merge` or `delete_insert`, other destinations, and
a catalog that can't be read are not checked; SQLLoad's own error names what is missing.

A sink its connection definitely can't write fails with `N011` before it starts, naming the
connection's user, the table and the missing privilege, and leaves the destination untouched. Its
model and the other nodes still build, and the build exits non-zero. `sqb plan` lists the refusal
with its warnings, in text and `--json`.

Before any sink delivers, `sqb build` also resolves each sink's table through its connection, as
SQLLoad will write it. SQLLoad writes into an existing table spelled the way the source spells
it: with `serving.DailyOrders` already in the destination, a sink with `table DailyOrders` writes
there rather than to `daily_orders`, as does a sink with `table dailyorders` on a warehouse whose
names ignore case. Compile can't see that, so when two sinks resolve to one table, both fail with
`N015`, naming each other and the table, and neither delivers. The same holds before either
table exists: `table DailyOrders` and `table dailyorders` both fail, naming both tables, since
whichever delivers first creates the table the other would then write into.

A sink runs only when its model builds in the same run, or when you select the sink itself. When
the model isn't built, the sink is skipped and says why, such as
`skipped: orders wasn't built (upstream raw_orders failed)`. An end-of-build error audit that reads
the model holds the sink back until it passes, and skips it when it fails. A sink you name, as
`sink:<model>.<sink>`, `kind:sink`, through a job or with `failed:<id>`, fails with `N014` instead
when its model or that audit fails in the same run, so a delivery you asked for never silently
doesn't happen and the build exits non-zero.

Cancelling or terminating the build stops a delivering sink before its next batch write or
commit, and it fails with `cancelled after N rows`. A `replace` or a full refresh leaves the
destination as it was; an `append`, `merge` or `delete_insert` keeps the batches it committed.
A statement already running on the destination finishes first.

A delivery SQLLoad can't complete fails with `N001` and SQLLoad's error. `sqb build --json` lists
each sink under `assets` with `kind` `sink`, its `target` and its `rows_loaded`, and run history
records it as a `sink` node.

A build you start from the server keeps the sinks it named, so the location's run process refuses them
in the same way. Two cases still treat a named sink as reached through its model: runs recorded by
an earlier SQLBuild server, whose run process skips the sink instead of refusing it, and the plan the
server shows for a run, which lists the sink's delivery but not that the run would refuse it.

When a build writes an integration results file for [Dagster](../../integrations/dagster.md)
or [Rivers](../../integrations/rivers.md), sink results aren't included, so those tools don't show
whether a sink was delivered, skipped or refused. The build output and `sqb build --json` show it.

## When a column's type changes

A sink's column types come from its model's SQL, so SQLLoad treats them as inferred. When the
model's column gets wider than the destination's, such as `INTEGER` to `BIGINT`, the sink fails
with SQLLoad's message and leaves the table as it was, unless the sink may widen it:

- `auto_widen true` on the sink's entry widens that sink's columns in place.
- `auto_widen = true` under `[settings]` in `sqlbuild_project.toml` does it for every sink, load and
  loader; an entry's own `auto_widen false` still refuses.

By default, a change the warehouse can make only by rewriting the table, such as a BigQuery column
to a type it can't widen in place, also needs `sqb build --allow-type-change-rebuild`. `sqb plan`
takes the same flag to plan the rebuild.

## ClickHouse tables another tool made

A sink into an existing ClickHouse table keeps its column types, keys and projections. A `DATE`
loads into a `Date` column and a `TIMESTAMP` into `DateTime64(3)`, checked first: a date outside
1970-01-01 to 2149-06-06, or a timestamp finer than a millisecond, fails the sink with SQLLoad's
message and leaves the table as it was. `on_sub_millisecond 'truncate'` on the sink's entry, or
`on_sub_millisecond = "truncate"` under `[settings]` for every sink, load and loader, cuts the
finer digits instead; an entry's own setting wins. An `append` or `delete_insert` can't truncate
its `cursor_column`, as its next run would read the cut rows again.

A full `replace` drops the columns the model no longer has, with the indexes and projections that
use them, on the run that drops them. When the table's sort, primary or partition key uses one,
the sink fails naming it and the table stays as it was; set `order_by` or `partition_by` on the
sink without the column. Other strategies, and `on_schema_change` `ignore` or `fail`, keep it.

`sqb plan` and `sqb build` show these changes before anything runs. They compare the model's
columns from compile with the table, under the sink's line:

```text
Sinks (1)
└── orders               sink serving
    ├── drop index          idx_note  on note
    ├── rebuild projection  by_c      without note
    └── drop column         note
```

A key or another column that uses a dropped column is a plan error with code `N016`: `sqb plan`
exits 1, and `sqb build` builds the models but fails the sink. When the plan can't compare, it says
why on a `changes not checked` line and still succeeds. That happens when the destination can't be
reached, when compile doesn't know all the model's columns, as with a model that selects `*`, or
when the sink delivers the model's existing table. `sqb plan --json` gives each sink's `changes` as `change`, `name` and `detail`, or its
`changes_not_checked` reason.

## DuckDB sinks

A sink can deliver into a DuckDB file. Define the connection with SQLLoad's keys for its kind:

```toml
[connections.archive]
kind = "duckdb"
database = "archive.duckdb"

[targets.prod.sinks.archive]
connection = "archive"
loader_schema = "orders"
```

SQLBuild opens the destination with its own DuckDB, the one that runs the build, and SQLLoad
writes through that connection. A relative `database` path is resolved from the project
directory, as the project's own DuckDB file is. The file gets a connection of its own, which
closes once the sink is delivered.

Each `write_strategy` works as it does for other destinations. These connections have some
limits:

- The connection takes only SQLLoad's keys for its kind. A key SQLLoad doesn't know, such as
  `read_only` or `attach`, fails compile with SQLLoad's message.
- The connection picks the file the sink writes. Set `database` on the connection, not on the
  sink.
- `database` names a file. A `:memory:` database fails compile, because the sink's table would
  vanish when the build ends, and so does an `md:` database, which is MotherDuck's.
- A sink can't write the build's own DuckDB file, through any connection, where it could replace
  the models' tables, or a file the build's connection attaches. The delivery fails, naming the
  connection and the file; point the sink at another file.
- Two sinks never write one table, even through two connections naming the same file. A
  relative path is resolved from the project directory first; a `database` set through a template
  is compared as written.

Sinks into MotherDuck connections aren't supported yet: compile refuses them by name.

## Which targets need the sink

Every target in `sqlbuild_project.toml` or `sqlbuild_local.toml` must configure each sink a model
uses, or switch it off with `enabled = false`. A target that says nothing fails compile:

```text
model 'orders_summary' uses sink 'serving', which target ci doesn't configure; add
[targets.ci.sinks.serving] to sqlbuild_project.toml, or set enabled = false there
```

`targets (...)` narrows an entry to the targets it lists. Only those targets need to configure the
sink; the others need nothing:

```sql
MODEL (sinks ((to serving, table orders_summary, write_strategy replace, targets (prod))));
```

A listed target must exist and must not switch the sink off.

## Dynamic models

A [dynamic model](dynamic.md) can have a sink only with
`refresh_on_build true`: the warehouse refreshes it on its own schedule otherwise, and there is no
build to deliver after. With `refresh_on_build true`, a build refreshes the model and then delivers
its sinks.

## What compile checks

- Every target a sink delivers on configures it or sets `enabled = false`.
- A sink's `connection` is defined and isn't one of SQLBuild's own connections.
- A DuckDB sink's connection takes only SQLLoad's keys and names a file, and the sink doesn't set
  `database`. A sink into a MotherDuck connection is refused; MotherDuck sinks aren't supported yet.
- SQLLoad accepts the sink's target keys and the model's table keys; its message names the setting,
  such as `[targets.prod.sinks.serving] needs a loader_schema`.
- SQLLoad can read the model's warehouse. A sink reads its model through the build's warehouse
  session, which SQLLoad reads on DuckDB, MotherDuck, Snowflake, BigQuery and Databricks; a sink on
  a model in any other warehouse fails compile.
- `enabled = false` comes alone.
- A sink entry's `full_refresh` is `true` or `false`.
- Two sinks never write one destination on a target. Compile names both models and sinks, the
  target and the destination; give each sink its own table.
- A sink entry's `table` is a table name, and the entry doesn't set `name` or `sql`: the sink
  delivers the model's rows to the table `table` names.
- A dynamic model with a sink sets `refresh_on_build true`.
