<!-- generated-by: sqlbuild skills -->

# Concurrency

> Choose how many models and runs SQLBuild works on at once: concurrency, slots, write claims, overlap and job concurrency limits.

Online: https://sqlbuild.com/docs/concepts/concurrency/

## Contents

- Models at once in a run: `concurrency`
- Runs at once on a server: `slots`
- Runs writing the same tables: write claims
- Runs on a local database file
- A job triggered while it runs: `overlap`
- Jobs sharing something else: job concurrency limits

SQLBuild has one setting for each kind of "not too much at once". Pick the row that matches what
you want:

| I want… | Use |
| --- | --- |
| More or fewer models building at once in a run | [`concurrency`](#models-at-once-in-a-run-concurrency) |
| At most N runs on this server | [`slots`](#runs-at-once-on-a-server-slots) |
| Two runs never writing the same tables at once | Nothing: automatic ([write claims](#runs-writing-the-same-tables-write-claims)) |
| Runs on a local DuckDB or SQLite file never opening it at once | Nothing: automatic ([one file](#runs-on-a-local-database-file)) |
| A job that's triggered while already running to wait, or be dropped | [`overlap = "queue"` or `"skip"`](#a-job-triggered-while-it-runs-overlap) |
| Jobs that don't share tables but share something else (an API with a rate limit, an SSH host, a heavy warehouse) never to exceed N at once | [A job concurrency limit](#jobs-sharing-something-else-job-concurrency-limits) |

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

## Runs at once on a server: `slots`

Each sandbox worker in `server.toml` runs at most `slots` runs of its location and target at once.
Further runs wait in the queue:

```toml
# server.toml
[[sandbox_workers.local]]
location = "orders"
target = "production"
server_url = "http://127.0.0.1:8000"
slots = 4
project_dir = "/srv/orders"
executable = "/usr/local/bin/sqb"
```

The server's total is the sum of its sandbox workers' `slots`. See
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

## Jobs sharing something else: job concurrency limits

Write claims keep runs off the same tables. A job concurrency limit caps jobs that share something
else: a supplier API with a rate limit, an SSH host, a warehouse that slows down under load.

**A job concurrency limit is just a name and a number that SQLBuild counts.** It never looks at the
API, host or warehouse. It only makes sure the runs taking the limit never hold more slots than it
allows.

Declare each limit in `sqlbuild_project.toml`, and change it for one target:

```toml
# sqlbuild_project.toml
[job_concurrency_limits]
supplier_api = 2
warehouse_heavy = 4

[targets.dev.job_concurrency_limits]
warehouse_heavy = 1
```

Two loader jobs share the supplier API, which allows two connections at once. Each takes one slot,
so both may run together, but a third job taking `supplier_api` waits:

```toml
# orchestration/jobs/load_suppliers_job.toml
name = "load_suppliers_job"
description = "Load supplier records from the supplier API"
select = "raw_suppliers"
job_concurrency_limits = { supplier_api = 1 }
```

```toml
# orchestration/jobs/load_prices_job.toml
name = "load_prices_job"
description = "Load supplier prices from the supplier API"
select = "raw_prices"
job_concurrency_limits = { supplier_api = 1 }
```

A job that needs more takes more slots. This backfill uses both API connections, so it runs only
when no other job holds a `supplier_api` slot, and nothing else takes one while it runs:

```toml
# orchestration/jobs/backfill_prices_job.toml
name = "backfill_prices_job"
description = "Reload every supplier price"
select = "raw_prices"
job_concurrency_limits = { supplier_api = 2 }
```

A job may take several limits. It starts only when every one has room, and takes all its slots at
once:

```toml
# orchestration/jobs/price_report_job.toml
name = "price_report_job"
description = "Fetch the latest prices and rebuild the heavy price report"
select = "+price_report"
job_concurrency_limits = { supplier_api = 1, warehouse_heavy = 2 }
```

| Field | Value |
| --- | --- |
| `[job_concurrency_limits]` in `sqlbuild_project.toml` | Each limit, a whole number of slots from `1` to `10000` |
| `[targets.<name>.job_concurrency_limits]` | The target's value for limits `[job_concurrency_limits]` declares |
| `job_concurrency_limits` on a job or job group | Each limit it takes, with its amount: a whole number of slots from `1` to the limit |

Details:

- Every limit is written with an amount: `job_concurrency_limits = { supplier_api = 1 }`.
- A limit the project doesn't declare fails `sqb compile` with `D017`, naming the job and the
  declared limits.
- An amount above the limit fails `sqb compile`. A job with `targets` is checked against those
  targets' values, and a job without `targets` against the project's value and each target's.
- A target can change only a declared limit. Naming another fails with `D001`, such as
  `targets.prod.job_concurrency_limits.supplier_apy changes a job concurrency limit
  [job_concurrency_limits] does not declare`.
- Limits are project policy, so `sqlbuild_local.toml` can't set them.
- Slots belong to their location and target: runs of another location or target never take them.
- A run that waits for a limit takes none of its slots, in that limit or any other, until all have
  room. An earlier queued run taking the same limit goes first.
- A job group takes every limit its members take, each at the largest amount, when it starts. Its
  members then use the group's slots, one member per limit at a time.
- The server can lower a limit for one sandbox worker with `job_concurrency_caps`, never raise it;
  see [Cap job concurrency limits](orchestration/server.md#cap-job-concurrency-limits).
  A job whose amount is above the cap takes every capped slot, and the location's health shows a
  warning naming it.
- The job's page shows each limit it takes, its value and the other jobs taking it. A queued run's
  wait names the full limit and the runs holding it.
