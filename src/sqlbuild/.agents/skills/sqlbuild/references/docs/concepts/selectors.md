<!-- generated-by: sqlbuild skills -->

# Selectors

> Target specific models, paths, tags, or DAG subsets with select and exclude flags.

Online: https://sqlbuild.com/docs/concepts/selectors/

## Contents

- Basic usage
- Selector types
- Graph expansion
- Path-between selectors
- Intersection
- Combining select and exclude
- Selecting from a past run
- Error handling

Selectors let you scope commands to specific subsets of your project. They work with `plan`, `build`, `test`, `audit`, `seed`, `clone`, and `diff`.

## Basic usage

```bash
sqb build daily_revenue
sqb build daily_revenue customer_status_snapshot
sqb build --select daily_revenue
sqb build --exclude stg_customers
```

Selectors can be written as positional arguments on `compile`, `plan`, `build`, `test`, `seed`, `freshness`, `audit`, and `check`, or with `--select` (or `-s` for short) on any command that selects. Both forms accept one or more names, can be combined, and are unioned. `--exclude` subtracts from the selected set.

When no `--select` is provided, all models are selected.

## Selector types

### Name

Select a single resource by name:

```bash
sqb build --select fact_orders
```

Bare names accept glob patterns. This selects every resource whose name starts with
`intermediate_`:

```bash
sqb build --select "intermediate_*"
```

Name globs compose with graph expansion. For example, `+intermediate_*` selects every matching
resource and all of their upstream dependencies. Quote patterns in shell commands so your shell
does not expand `*` against files in the current directory.

### Tag

Select all models with a specific tag:

```bash
sqb build --select tag:staging
sqb build --select tag:acceptance
```

### Path

Select all models under a directory path:

```bash
sqb build --select path:sql/models/marts
sqb build --select sql/models/marts
sqb build --select path:sql/models/intermediate
```

Any name containing `/` is treated as a path selector, so `path:sql/models/marts` and a bare `sql/models/marts` work the same way. Path selectors require an explicit root directory: `sql/models/` for SQL models or `python/nodes/` for Python nodes. Nested paths work too: `sql/models/staging/orders` or `python/nodes/exports`. A path that holds managed loaders selects the sources they fill; see [Seed, source and load](#seed-source-and-load).

### Seed, source and load

```bash
sqb build --select seed:waffle_types
sqb build --select source:raw__orders
sqb build --select load:shop+
```

A [managed source](python-nodes/loaders.md) is selected as its source, and building
it runs its loader. A selector that matches the loader selects that source instead: the loader's
folder, such as `python/nodes/loaders`, and `kind:loader` select every source their loaders fill.
`loader:<name>` on a managed source's loader is refused with `S007`, which names the source to
select:

```text
loader selector 'raw__orders' matches managed source loader 'raw__orders'; select it as source:raw__orders
```

### Sink

A [model sink](models/sinks.md) is selected as `sink:<model>.<sink>`, and a glob
matches either part:

```bash
sqb plan --select sink:orders.serving
sqb plan --select "sink:orders.*"
sqb plan --select "sink:*.serving"
```

Selecting a model selects its sinks, so `orders` and `orders+` both plan `orders` and its sinks,
and `--exclude orders` leaves them out. A sink selected alone delivers from the model's existing
table; `+sink:orders.serving` also rebuilds `orders` and what it reads, and so plans `orders`'s
other sinks and the sinks of the models it reads too. A bare name never names a sink.

### Kind

Select every node of one kind:

```bash
sqb build --select kind:seed
sqb build --select "kind:model,path:sql/models/marts"
sqb build --select +kind:asset
```

The kinds are `model`, `source`, `load`, `sink`, `seed`, `udf`, `table_fn`, `asset`, `loader`
and `check`, as the server's catalog names them, and `function`, which selects both `udf` and
`table_fn`. Kind selectors compose with `+`, `,` and `--exclude`
like tag selectors. An unknown kind is an error that names the closest kinds, and a kind your
project has no nodes of is an error, as an unused tag is.

### Job and job group

Select the SQL and Python nodes a [job or job group](orchestration.md) builds. Job and
job group names are globally unique, so a bare name works. `job:` is the explicit form for a job and
`job_group:` for a job group; both accept glob patterns:

```bash
sqb build nightly_orders_job
sqb build --select job:nightly_orders_job --exclude order_totals
sqb build --select "job:nightly_orders_job,tag:finance"
sqb build --select job_group:daily_job_group
```

A job selects its own `select` minus its own `exclude`. A job group selects the union of its jobs.
`job:` matches jobs only and `job_group:` job groups only. Naming a job group with `job:` is an
`S007` error that names the `job_group:` selector to use, and the other way round.
Naming a job also applies its settings to its nodes; see
[Settings when a build names a job](orchestration/jobs.md#settings-when-a-build-names-a-job).
A job or job group declared with `targets` is selectable only when the command's target is one of
them, as on the server.
Job selectors compose with `+`, `,` and `--exclude` like any other selector. A job's own selection
cannot name another job, and path-between selectors cannot start or end at a job.

`jobpath:` selects what the jobs declared in a folder below `orchestration/jobs` select, subfolders
included. A job group is declared under `orchestration/job_groups`, so `jobpath:` never selects one:

```bash
sqb build --select jobpath:billing/
sqb build --select "jobpath:billing/,tag:finance"
```

`jobpath:` selects nodes only: unlike naming a job, it doesn't apply the jobs' settings. In `sqb build`
and `sqb plan` it skips the folder's clone and janitor jobs, which a build doesn't run. A folder no
job is declared in is an error that names the closest folders.

SQLBuild reads job and job group files without running project Python.

### Unit test

`sqb test` and `sqb build` select SQL unit tests by name. Test names are globally unique, so a bare
name works; `test:` is the explicit form and accepts glob patterns:

```bash
sqb test order_status_rules
sqb test "test:orders_*" stg_customers
```

Test selectors are unioned with other selectors and cannot use `+` or `,`. Other commands reject
them with `S013`.

### Audit

`audit:` selects an audit by name, the end-of-build singular audits included, and accepts glob
patterns:

```bash
sqb build audit:orders_match_payments
sqb audit "audit:not_null_*"
sqb build daily_revenue audit:revenue_reconciles
```

An audit has no upstream or downstream nodes, so `+` adds nothing to it, and it composes with `,`
and `--exclude` like any other selector. An audit selected by name runs whether or not its target
is in the selection: when the build doesn't build the target, the audit runs after everything else,
against the target as it is. `sqb plan` lists audits selected by name under `Audits`, and its
`--json` output under `audits`.

`plan`, `build`, `test`, `audit`, `seed` and `load` accept `audit:`. `check` rejects it with `C682`
and points to `sqb audit`. Other commands, such as `compile`, reject it with `S010`, as local
`freshness` and `clone` do.

## Graph expansion

### Upstream

Select a model plus all its upstream dependencies:

```bash
sqb build --select +daily_activity_rollup
```

### Downstream

Select a model plus all its downstream dependents:

```bash
sqb build --select fact_orders+
```

### Bidirectional

```bash
sqb build --select +fact_orders+
```

Graph expansion works with all selector types:

```bash
sqb build --select +tag:marts
sqb build --select path:sql/models/staging+
```

## Path-between selectors

Select all models on every path between two nodes:

```bash
sqb build --select fact_orders~daily_activity_rollup
```

With endpoint expansion:

```bash
sqb build --select +fact_orders~daily_activity_rollup+
```

This selects:
- All upstreams of `fact_orders`
- Every model on the path between `fact_orders` and `daily_activity_rollup`
- All downstreams of `daily_activity_rollup`

This is useful for rebuilding a specific slice of the DAG without manually listing every model in between.

## Intersection

Use commas to intersect selector results:

```bash
sqb build --select "tag:staging,path:sql/models/finance"
```

This selects only models that match *both* conditions - in this case, models tagged `staging` that are also under the `sql/models/finance` directory.

Graph expansion applies to the part it is written on, before the parts are intersected.
`+orders,kind:source` selects `orders` and everything upstream of it, then keeps only the sources:
the sources `orders` reads. `kind:source,+orders` means the same. Spaces separate selectors, whose
results are unioned, so `tag:finance kind:seed` selects nodes tagged `finance` and every seed.

## Combining select and exclude

```bash
# Build all marts except daily_revenue
sqb build --select path:sql/models/marts --exclude daily_revenue

# Build everything upstream of fact_orders, excluding staging models
sqb build --select +fact_orders --exclude tag:staging
```

## Selecting from a past run

Three selectors select from a run that already happened:

| Selector | Selects |
| --- | --- |
| `run:<id>` | Every node the run selected |
| `failed:<id>` | The nodes that failed, were cancelled or never ran, and the audits that failed, not counting ignored audit failures. When a failure stops a build early, such as with `--fail-fast`, the first nodes it didn't reach never ran, and `failed:<id>+` adds what reads them |
| `skipped:<id>` | The nodes the run skipped, such as those reading a failed node |

They compose like any other selector, so `failed:<id>+` reruns what didn't succeed and everything
downstream of it, and `run:<id> --exclude skipped:<id>` repeats what the run didn't skip:

```bash
sqb plan failed:20261125T142600Z_1732548e8aea+
sqb build failed:20261125T1426+
sqb build model_a model_b failed:20261125T1426+
```

The last command builds `model_a` and `model_b` too, for example when a failed audit read them
and they don't exist in the target yet.

### Starting from the run's settings

A command that selects from a past run starts from the settings that run was launched with, so a
rerun repeats the run as it ran. If the run was `sqb build orders --full-refresh --vars '{"region": "eu"}'`,
these two commands run the same way:

```bash
sqb build failed:01a1d3b9+
sqb build failed:01a1d3b9+ --full-refresh --vars '{"region": "eu"}'
```

| You type | Result |
| --- | --- |
| A flag the run also had, such as `--warehouse SMALL` | Your value wins |
| `--vars` | Merges key by key with the run's variables; your keys win |
| Nothing for a setting | The run's value applies |
| `--no-inherit` | Only the run's nodes, with only the flags you type |

The run's cursor window carries over as its cursor flags, so `sqb load failed:<id>` loads the
failed load's window again. Settings the command's verb doesn't take are left out, for example a
build's `--full-refresh` when you `sqb test` its failures.

A command starts from one run's settings. Selecting from two different runs is an `S000` error
that names both; select from one run, or pass `--no-inherit`.

`<id>` is the run's full ID or a prefix of at least 8 characters that only one run starts with;
wildcards are not accepted. A prefix that more runs start with is an error that lists them.

Without `--server`, the run comes from the project's local [Recall](../cli/recall.md) history,
which needs the default SQLite store. To list the latest local runs:

```bash
sqb recall query "SELECT run_id, MIN(occurred_at) AS started FROM events
  WHERE run_id IS NOT NULL GROUP BY run_id ORDER BY started DESC LIMIT 5"
```

With `--server`, `--location-id` and an [`sqb login`](../cli/login.md) session, the run comes from
the server's runs of that location on the command's target, as the web UI shows them:

```bash
sqb plan failed:0192c1a4+ --server https://control.example.com --location-id <uuid>
```

`plan`, `check` and the commands that run nodes (`build`, `test`, `audit`, `seed`, `load`,
`freshness` and `clone`) read past runs; other commands, such as `compile`, reject run selectors
with `S010`. `check` reads only the run's checks, never its settings, and rejects a run with no
checks with `C682`.

### Details

- A run selector inside `--exclude` takes nothing from its run's settings.
- A rerun of a job's run on the server applies that job's settings, with or without `--no-inherit`.
- Locally, the settings come from the run's Recall record, which holds the flags that run ran
  with, so a rerun of a job's build repeats those flags, not the job's settings. A run without a
  record, because it ran before SQLBuild recorded run settings or with
  [`record_settings = false`](observability/recall.md#settings), is an `S000`
  error. Pass `--no-inherit` to select its nodes anyway.
- The web UI's Plan page and the control API start from the run's settings in the same way.

## Error handling

Unknown names, empty paths, malformed selectors, and unsupported selector types fail before
planning with the relevant error code and suggestion:

| Code | Cause |
|------|-------|
| `S000` | Unknown tag; short, missing, or ambiguous run ID; or a past run whose settings a command can't start from |
| `S003` | Malformed path-between (`~`) selector |
| `S007` | Unknown resource, kind, job, job group or audit name (suggests the closest match or the right selector type), or `loader:` on a managed source |
| `S009` | Path selector matches no nodes |
| `S010` | `audit:` or run selector passed to a command that does not accept it |
| `S012` | Path selector missing its `sql/models/` or `python/nodes/` root |
| `S013` | Unit-test selector passed to a command other than `sqb test` or `sqb build` |
