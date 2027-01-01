<!-- generated-by: sqlbuild skills -->

# Jobs

> Declare build, clone, and janitor jobs, per-job settings, overlap, retries, and run process container limits.

Online: https://sqlbuild.com/docs/concepts/orchestration/jobs/

## Contents

- Declare a job
- Clone and janitor jobs
- Settings when a build names a job
- A server build that names jobs
- Running part of a job
- Overlap and retries
- Rename models in jobs

A job names the nodes a server builds, clones, or cleans up together. Write one `.toml` file per job
under `orchestration/jobs/`, with a name ending in `_job`.

## Declare a job

A build job runs its `select` minus `exclude`, using the same [selector grammar](../selectors.md)
as `sqb build`:

```toml
# orchestration/jobs/nightly_orders_job.toml
name = "nightly_orders_job"
description = "Orders and their daily totals"
select = "+order_totals"
exclude = "tag:deprecated"
targets = ["production"]
owner = "Orders team"
overlap = "skip"
job_concurrency_limits = { warehouse_heavy = 1 }
schedule = { cron = "0 2 * * *", timezone = "Europe/London" }

[retry]
attempts = 3
delay_seconds = 600

[settings]
concurrency = 4
vars = { batch_size = 500 }

[container_limits]
memory = "3g"
cpus = 2
```

| Key | Required | Value |
| --- | --- | --- |
| `name` | Yes | Globally unique name ending in `_job` |
| `description` | Yes | Shown on the job's page |
| `select` | Yes (except janitor jobs) | Nodes the job builds or clones |
| `exclude` | No | Nodes removed from `select` |
| `targets` | No | Targets the job exists in (all targets when omitted); an unknown name fails compile with D017 |
| `owner` | No | Shown on the job's page and in the job list |
| `overlap` | No | `queue` (default) or `skip`; see [Overlap and retries](#overlap-and-retries) |
| `job_concurrency_limits` | No | Slots of each job concurrency limit the job takes, such as `{ warehouse_heavy = 1 }`; see [Job concurrency limits](../concurrency.md#jobs-sharing-something-else-job-concurrency-limits) |
| `schedule` | No | Cron or calendar schedule; see [Schedules and calendars](schedules-and-calendars.md) |
| `[retry]` | No | `attempts` (`2`–`11`) and `delay_seconds` (`0`–`86400`); applies to the job's runs and to builds naming the job; see [Overlap and retries](#overlap-and-retries) |
| `[clone]` | No | Turns the job into a clone job; see [Clone and janitor jobs](#clone-and-janitor-jobs) |
| `[janitor]` | No | Turns the job into a janitor job; see [Clone and janitor jobs](#clone-and-janitor-jobs) |
| `[settings]` | No | Build jobs only. Build options (`concurrency`, `vars`, `full_refresh`, `changed`, `run_tests`, `build_functions`, `ignore_audit_failures`, `warehouse`, etc.); cannot set `select` or `exclude` |
| `[container_limits]` | No | Docker run process limits (`memory`, `cpus`, `pids`); see [Limit run process containers](server.md#limit-run-process-containers) |

Select pipelines by folder or tag rather than listing nodes individually; rule `SQBRORCHESTRATION101`
flags jobs naming more than three individual nodes. See
[Orchestration Rules](../rules/orchestration-rules.md).

## Clone and janitor jobs

Add `[clone]` to copy selected relations from another target (as `sqb clone` does), or `[janitor]`
to archive and prune stale relations on the job's target (as `sqb janitor --auto-approve` does):

```toml
# orchestration/jobs/refresh_dev_job.toml
name = "refresh_dev_job"
description = "Copy finance models from production every morning"
select = "tag:finance"
targets = ["dev"]
schedule = { cron = "0 6 * * *", timezone = "UTC" }

[clone]
from = "prod"
```

```toml
# orchestration/jobs/weekly_cleanup_job.toml
name = "weekly_cleanup_job"
description = "Archive and drop relations the project no longer builds"
schedule = { cron = "0 3 * * SUN", timezone = "UTC" }

[janitor]
retention_days = 14
```

| Key | Value |
| --- | --- |
| `clone.from` | Source target to copy from (must be configured and differ from the job's target) |
| `clone.hard_copy` | `true` to copy data even where zero-copy cloning is available |
| `clone.concurrency` | Most relations a run copies at once; overrides the target's and project's `concurrency` |
| `janitor.retention_days` | Overrides project `retention_days` |
| `janitor.direct_state_history_versions` | Overrides how many state-history versions are kept |
| `janitor.keep_in_use` | `true` to keep relations read within `in_use_window` |

| Rule | Clone job | Janitor job |
| --- | --- | --- |
| Allowed in a job group | No | No |
| `[settings]`, full refresh, or backfill window | No | No |
| `[retry]` | Yes | No |
| `select` / `exclude` | Models, seeds, sources, and functions | Not allowed |
| Selectable by name in `sqb build` or `sqb plan` | No: run it with `sqb clone --from <from> --to <target> --select job:<job>` | No: run it with `sqb janitor --job <job>` |

## Settings when a build names a job

When `sqb build`, `sqb plan`, or a server ad-hoc build selects a job by name (`nightly_orders_job`,
`job:nightly_orders_job`, or `job:nightly_*`), it applies the job's `[settings]` to the job's own
nodes. Selecting the same nodes by tag or path does not apply job settings. Pass `--no-job-settings`
to ignore them.

Precedence (first set wins):

1. CLI flag (replaces the setting across all named jobs, settling disagreements; `--vars` replaces
   only the variables it sets, and the jobs' other variables still apply)
2. Named job's `[settings]`
3. Target setting
4. Project setting

Note: `SQLBUILD_CONCURRENCY` acts as a configured limit rather than a CLI flag, so per-job
`concurrency` limits still apply alongside it.

Some settings are **node-scoped**, so one build naming two jobs can apply different values to each
job's nodes:

| Setting | Scope |
| --- | --- |
| `full_refresh` | Rebuilds the job's incremental models from scratch and recreates its functions |
| `run_tests` | SQL unit tests of the job's models |
| `build_functions` | Every function the job's selection holds, including those its models call; a build naming several jobs creates a function when any job holding it sets `true` |
| `ignore_audit_failures` | Audits of the job's nodes (and singular audits whose referenced nodes all ignore failures) |
| `warehouse` | Name of a warehouse of the build target, such as `"large"`, for the job's nodes; see [A job's own warehouse](../adapters/snowflake.md#a-jobs-own-warehouse) |
| `query_tag` | Your own text in the tag of every statement the job's SQL nodes send; a model's own `query_tag` wins ([Adding your own text to a build's tags](../observability.md#adding-your-own-text-to-a-builds-tags)) |
| `concurrency` | Concurrent node cap for that job; the build's overall limit is `max(configured, sum(job limits))` |
| `[retry]` | Reruns of the job's failed SQL nodes; see [Overlap and retries](#overlap-and-retries) |

Every other setting (`vars`, `changed`, `fail_fast`, etc.) is **build-wide**: all named jobs must
agree on it unless a CLI flag overrides it. For `vars`, they must agree on every variable `--vars`
does not set. Named jobs disagreeing on a build-wide setting fail with
`S027`, as do two named jobs giving one node different values; `S027` then lists every such node.

A job's settings apply only to the job's own selection (`+job:nightly_orders_job` builds upstream
nodes without the job's settings). A function takes a job's settings only when the job's `select`
names it directly, by name, `kind:function` or tag; a function the job reaches through `+`
or `~`, or only needs to build its models, is built without them. `sqb plan --json` exposes
`full_refresh_jobs`, `job_warehouses`, `job_concurrency`, `run_tests` and `build_functions`, which
map what decided whether SQL unit tests run or functions are created (`job <name>`,
`target <name>` or `project settings`) to its value.

## A server build that names jobs

On a server, an ad-hoc build whose every selector names a job, such as
`sqb build --select job:orders_job job:inventory_job` on the Plan page or through the API, runs each
job as its own run:

| The build names | It runs as |
| --- | --- |
| One job, such as `job:orders_job` | A run of that job, listed in its history, with its retry policy |
| One job narrowed, such as `job:orders_job,tag:finance` or with `--exclude` | A [partial run](#running-part-of-a-job) of that job |
| Several jobs, or a pattern matching several | A group run labelled `ad hoc · orders_job + inventory_job`, with one member run per job |

In a group run, each member is a run of its job, with the job's settings, warehouse and retry
policy and the command's flags. A member waits for the members that build the nodes its nodes read;
the others run side by side. A node two named jobs select is built once, by the first job in that
order, and a job left with no node of its own isn't in the run. The Plan page plans each member on
its own, in that order.

A build that also selects other nodes, puts `+` on a job, names one job twice, or names jobs that
read each other's nodes stays one ad-hoc run, which applies the jobs' settings as described above
except `[retry]`: it doesn't retry.

## Running part of a job

A manual or API run of a job with `select` or `exclude` (on the Plan page, a command such as
`sqb build --select job:<job> --exclude <node>`) builds only the job's nodes they keep, with the
job's settings. It is a partial run: the job's run history tags it **partial**, and it doesn't
count as a run of the job.

- A `run_event` sensor on the job never fires for it. Only a group's sensor can opt in to filtered
  runs, with [`scopes`](sensors.md).
- A queued partial run doesn't take the place of a schedule's tick; the tick queues its own run.

A run page's **Rerun what didn't succeed + downstream** (`failed:<run>+,run:<run>`) isn't partial.
A job's own `select` and `exclude` don't make its runs partial.

## Overlap and retries

- **`overlap = "queue"` (default):** a schedule tick or sensor request arriving while the job is
  queued or running queues another run.
- **`overlap = "skip"`:** skips the tick or sensor request and logs it in the trigger's tick history
  without starting a run. Manual runs, reruns, backfills, and catch-up ticks always queue.
- **Missed times:** when several due times pass without a tick, for example while no server runs
  the scheduler or the schedule is paused, only the latest starts a run, as one catch-up tick. Its
  row in the tick history says how many times it covers,
  for example "3 missed times", or "100,000+ missed times" above 100,000, and hovering the tag
  shows the first and last of them.

| Sensor type | Skipped request while job is running |
| --- | --- |
| `run_event`, `node_event`, `platform_event` | Dropped |
| `source_new_data`, `source_stale` | Checked again on the next poll; starts once the job is idle if still true |
| Polling sensor | Starts once idle if the sensor returns the same `run_key` again |

With `[retry]`, a failed node of one of the job's runs on a server, and the nodes it skipped, are
retried after `delay_seconds` until they succeed or reach `attempts` total runs (counted per node).
An asset with its own [retry policy](../python-nodes/assets.md#retries) has already used
its retries when it fails, so neither it nor the nodes it skipped are retried, and a job group's
member holding it gets no automatic retry.
A retry can start while unrelated nodes of the same run are still building once its own upstreams
are done; nodes failing while a retry is queued join it. Cancelling a run cancels its queued
retries, and manually rerunning a node removes it from a queued retry. A job group's member retries
its unfinished nodes once it ends, counting attempts per member; see
[Member outcomes, retries, and cancellation](job-groups.md#member-outcomes-retries-and-cancellation).

Every failure is retried, whatever its error.

`sqb build` on the command line applies a job's `[retry]` when it names the job
(`--select job:nightly_orders_job`) or a job group holding it. A failed SQL node of the job is rerun
after `delay_seconds` until it succeeds or reaches `attempts` runs, and the nodes that read it wait
for it. Each failed attempt prints a `Retry` line with its error. A node that failed after writing
its table, such as in a post-hook, isn't rerun, nor is an incremental append that failed while
writing. Loads, microbatch models and the audits `sqb plan` lists under `Audit gates` aren't rerun
either. `--no-job-settings` turns the job's `[retry]` off.

| Python node | Takes the job's `[retry]` |
|-------------|---------------------------|
| Asset without `retry` | Yes, rerun after any exception |
| Asset with its own [retry policy](../python-nodes/assets.md#retries) | No; its policy decides, even a single attempt |
| Check | Yes when it raises; a check that returns a failure isn't rerun |
| Loader | No |

Two jobs named in one build that give a node different `[retry]` tables fail it with `S027`. An
asset with its own retry policy and a loader, which takes no job's `[retry]`, never fail this way. A
check takes the jobs of the asset it checks, so it fails
with `S027` even when that asset has its own policy. Set `[retry]` in only one of them, or pass
`--no-job-settings`.

## Rename models in jobs

`sqb rename` and `sqb mv` automatically update exact model names (including inside `+`, `,`, and
`~` expressions) in job and job group selectors:

```bash
sqb rename stg_orders stg_orders_clean
```

Folder selectors move when every model in the folder moves to the same destination; partial folder
moves print a note to check manually. Selectors in multi-line TOML strings require a manual edit and
block the refactor. Tags, globs, and `job:` selectors are left unchanged.
