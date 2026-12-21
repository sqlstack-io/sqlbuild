<!-- generated-by: sqlbuild skills -->

# Concurrency

> Choose how many models and runs SQLBuild works on at once: concurrency, max_workers, write claims, overlap and pools.

Online: https://sqlbuild.com/docs/concepts/concurrency/

## Contents

- Models at once in a run: `concurrency`
- Runs at once on a server: `max_workers`
- Runs writing the same tables: write claims
- Runs on a local database file
- A job triggered while it runs: `overlap`
- Jobs sharing something else: pools

SQLBuild has one setting for each kind of "not too much at once". Pick the row that matches what
you want:

| I want… | Use |
| --- | --- |
| More or fewer models building at once in a run | [`concurrency`](#models-at-once-in-a-run-concurrency) |
| At most N runs on this server | [`max_workers`](#runs-at-once-on-a-server-max_workers) |
| Two runs never writing the same tables at once | Nothing: automatic ([write claims](#runs-writing-the-same-tables-write-claims)) |
| Runs on a local DuckDB or SQLite file never opening it at once | Nothing: automatic ([one file](#runs-on-a-local-database-file)) |
| A job that's triggered while already running to wait, or be dropped | [`overlap = "queue"` or `"skip"`](#a-job-triggered-while-it-runs-overlap) |
| Jobs that don't share tables but share something else (an API with a rate limit, an SSH host, a heavy warehouse) never to exceed N at once | [A pool](#jobs-sharing-something-else-pools) |

## Models at once in a run: `concurrency`

`concurrency` is how many models, tests and other nodes one command or run builds at once. Set a
project default, change it per target, or give one job its own value:

```toml
# sqlbuild_project.toml
[settings]
concurrency = 4

[targets.prod]
concurrency = 8
```

```toml
# orchestration/jobs/nightly_orders_job.toml
[settings]
concurrency = 2
```

`--concurrency` on the command line wins over all of them; see
[Target concurrency](project-configuration.md#target-concurrency) for the full order.
A job's `concurrency` limits how many of that job's nodes build at once in a build that names the
job; see [Settings when a build names a job](orchestration/jobs.md#settings-when-a-build-names-a-job).
The job's page shows the value its runs use on the target and where it came from.

### Python assets in a run

Python assets that don't depend on each other run at once, up to `concurrency`, each on its own
warehouse connection. Discovered items also stay within their set's `max_parallel`; see
[Running items in parallel](python-nodes/discovered-nodes.md#running-items-in-parallel).

- Loaders whose upstream reads no models, and the Python assets they or a load need, run before
  the SQL build. Each node starts as soon as its own upstream nodes finish, within the same
  `concurrency`, except discovered items, which run up to their set's `max_parallel` even above it.
- Other Python assets run in the SQL build. Each starts once the models it reads and its upstream
  assets finish, and takes one of the run's `concurrency` slots, as a SQL node does.
- Assets in the SQL build, and any running at once, run on worker threads: shared providers and
  module-level state must be thread-safe, and an asset can't install signal handlers.
- On Ctrl-C, a stop or the build's [`max_duration`](../cli/build.md#duration-limit), SQLBuild
  cancels the running assets' statements and waits up to 5 seconds for them; providers are not
  torn down if an asset is still running then.
- On an in-memory DuckDB, MotherDuck or SQLite database, Python assets run one at a time.

### Loads, loaders and sinks in a run

Each `load:` node, Python loader and sink takes one `concurrency` slot, but SQLLoad loads up to
four of its tables at once, each on its own warehouse connection. A run of `concurrency = 2` with
two loads running can therefore hold eight load connections.

Every load, loader and sink a process runs shares one memory budget: 80% of a container's memory
limit, else half the machine's memory. Each reserves what it plans to use from that budget before
it loads, and waits while the others hold too much, so loads running at once never plan past it
together. A load that would need more than the whole budget on its own fails before it starts.

## Runs at once on a server: `max_workers`

Each launcher in `server.toml` runs at most `max_workers` runs of its location and target at once.
Further runs wait in the queue:

```toml
# server.toml
[[launchers.local]]
location = "orders"
target = "production"
server_url = "http://127.0.0.1:8000"
max_workers = 4
project_dir = "/srv/orders"
executable = "/usr/local/bin/sqb"
```

The server's total is the sum of its launchers' `max_workers`. See
[Configure the server](orchestration/server.md#configure-the-server).

## Runs writing the same tables: write claims

Nothing to configure. A run claims each node it writes in its target and builds a node only while it
holds the claim. A run that writes nodes another run has claimed still starts: it builds the rest and
waits for each held node, which passes to the run that has waited longest once the holder is done
with it. The run page and the Overview name each node a run waits for and the run holding it, and
the run's log records when it starts waiting and when a release hands it each node. Runs that write
different nodes run side by side.

A run gives up a node once the node and every node in the run that reads it have finished, or as
soon as a failure means the run will never build it. So a rerun of a failed node and what it blocked
can start while the original run still builds the rest. A build that runs Python assets reading its
models keeps every node it holds until it ends, and a build that runs Python loaders waits for every
source it writes before it starts.

## Runs on a local database file

Nothing to configure. A local DuckDB or SQLite file can be open in only one process at a time, so a
location's runs on the same file run one after another, whichever target they belong to. The other
runs wait in the queue, and their wait names the file and, in the same target, the run using it. Runs
of a job group's members take the file in turn, and so does a retry or rerun of a run's failed nodes:
it starts once that run ends, not while it still builds the rest. Two spellings of one path, such as
a relative path or a symbolic link, count as the same file. Runs in another location never wait for
it.

If the location can't resolve the target's connection when it publishes, for example because it
names an unset secret, its runs don't wait for the file.

## A job triggered while it runs: `overlap`

```toml
# orchestration/jobs/nightly_orders_job.toml
overlap = "skip"
```

With `queue` (the default), a schedule tick or sensor request that arrives while the job is queued
or running queues another run, which starts after the first. With `skip`, it starts no run. Runs
people start, reruns and backfills always queue. See
[Overlap and retries](orchestration/jobs.md#overlap-and-retries).

## Jobs sharing something else: pools

Write claims keep runs off the same tables. A pool limits jobs that share something else: a
supplier API with a rate limit, an SSH host, a warehouse that slows down under load.

**A pool is just a name and a number that SQLBuild counts.** It never looks at the API, host or
warehouse. It only makes sure the runs taking the pool never hold more slots than its limit.

Declare each pool with its limit in `sqlbuild_project.toml`, and change a limit for one target:

```toml
# sqlbuild_project.toml
[pools]
supplier_api = 2
warehouse_heavy = 4

[targets.dev.pools]
warehouse_heavy = 1
```

Two loader jobs share the supplier API, which allows two connections at once. Each takes one slot,
so both may run together, but a third job taking `supplier_api` waits:

```toml
# orchestration/jobs/load_suppliers_job.toml
name = "load_suppliers_job"
description = "Load supplier records from the supplier API"
select = "raw_suppliers"
pools = { supplier_api = 1 }
```

```toml
# orchestration/jobs/load_prices_job.toml
name = "load_prices_job"
description = "Load supplier prices from the supplier API"
select = "raw_prices"
pools = { supplier_api = 1 }
```

A job that needs more of the pool takes more slots. This backfill uses both API connections, so it
runs only when no other job holds a `supplier_api` slot, and nothing else takes one while it runs:

```toml
# orchestration/jobs/backfill_prices_job.toml
name = "backfill_prices_job"
description = "Reload every supplier price"
select = "raw_prices"
pools = { supplier_api = 2 }
```

A job may take several pools. It starts only when every one has room, and takes all its slots at
once:

```toml
# orchestration/jobs/price_report_job.toml
name = "price_report_job"
description = "Fetch the latest prices and rebuild the heavy price report"
select = "+price_report"
pools = { supplier_api = 1, warehouse_heavy = 2 }
```

| Field | Value |
| --- | --- |
| `[pools]` in `sqlbuild_project.toml` | Each pool's limit, a whole number of slots from `1` to `10000` |
| `[targets.<name>.pools]` | The target's limit for pools `[pools]` declares |
| `pools` on a job or job group | Each pool it takes, with its amount: a whole number of slots from `1` to its limit |

Details:

- Every pool is written with an amount: `pools = { supplier_api = 1 }`.
- A pool the project doesn't declare fails `sqb compile` with `D017`, naming the job and the
  declared pools.
- An amount above the pool's limit fails `sqb compile`. A job with `targets` is checked against
  those targets' limits, and a job without `targets` against the project's limit and each target's.
- A target can change only the limit of a declared pool. Naming another pool fails with `D001`,
  such as `targets.prod.pools.supplier_apy changes a pool [pools] does not declare`.
- Limits are project policy, so `sqlbuild_local.toml` can't set them.
- Slots belong to their location and target: runs of another location or target never take them.
- A run that waits for a pool takes none of its slots, in that pool or any other, until all have
  room. An earlier queued run taking the same pool goes first.
- A job group takes every pool its members take, each at the largest amount, when it starts. Its
  members then use the group's slots, one member per pool at a time.
- The server can lower a limit for one launcher with `pool_caps`, never raise it; see
  [Cap pools](orchestration/server.md#cap-pools). A job whose amount is above the cap takes the whole
  capped pool, and the location's health shows a warning naming it.
- The job's page shows each pool it takes, its limit and the other jobs taking it. A queued run's
  wait names the full pool and the runs holding it.
