<!-- generated-by: sqlbuild skills -->

# sqb build

> Compile, plan, and execute the selected build lifecycle.

Online: https://sqlbuild.com/docs/cli/build/

## Contents

- Usage
- Global options
- Flags
- Fast iteration
- Building only what changed
- Execution order
- Output
- Deferred builds
- Failure behavior
- Limits
- Fingerprints
- Run records
- Runtime artifacts

Compiles, plans, and executes the selected build lifecycle, running the full selected scope. Use
`--no-tests` and `--no-audits` to skip validation for fast iteration.

## Usage

```bash
sqb build [SELECTOR ...] [flags]
```

Positional `SELECTOR` arguments work like `--select`, and both forms can be combined.

## Global options

These options apply to every `sqb` command. `--project-dir`, `--no-color`, and `--debug` go
before or after the command name, as in `sqb --debug build` or `sqb build --debug`. Under
`sqb dbt`, put `--project-dir` before `dbt`: after it, `--project-dir` is passed to dbt as dbt's
own option. `--version` works only directly after `sqb`, as in `sqb --version`:

| Option | Description |
|--------|-------------|
| `--project-dir <path>` | Run against the project in `<path>` instead of the current directory |
| `--no-color` | Print without colour |
| `--debug` | Print detailed progress, the SQL each step runs, and internal diagnostics to stderr; implies `--verbose` |
| `--version`, `-V` | Print the SQLBuild version |

## Flags

| Flag | Description |
|------|-------------|
| `--target` | Build against a configured target instead of the active/default target |
| `--no-tests` | Skip SQL unit tests; a build never runs [Python tests](test.md#python-tests) |
| `--no-audits` | Skip audits |
| `--ignore-audit-failures` | Run every audit, but let failures through: staged tables are promoted, incremental batches applied and downstream nodes built. Failures are listed as ignored; see [Ignoring audit failures](../concepts/audits.md#ignoring-audit-failures). Not allowed with `--no-audits` |
| `--no-ignore-audit-failures` | Let audit failures block the build even where `ignore_audit_failures` is set |
| `--no-python` | Skip read-side Python assets (loader-side Python still runs for selected sources) |
| `--no-sql-analysis` | Disable compile-time SQL analysis (`--no-sql-validation` is an alias) |
| `--no-cache` | Bypass the reusable compile-analysis cache for this invocation |
| `--discover` | Run the project's `@discover` functions with the target's providers for this command, instead of compiling each `for_each` asset as its placeholder; nothing is saved. See [Discovered nodes](../concepts/python-nodes/discovered-nodes.md) |
| `--full-refresh` | Drop and rebuild selected models unless a model sets `full_refresh false`; `full_refresh true` forces a model even without this flag |
| `--no-job-settings` | Ignore the settings of the jobs the selection names; see [Settings when a build names a job](../concepts/orchestration.md#settings-when-a-build-names-a-job) |
| `--changed` | Build only the selected models and seeds that changed, and what they reach downstream; `--changed=definition,source_data` picks what counts. See [Building only what changed](#building-only-what-changed) |
| `--reach` | With `--changed`: `job` stops at models another scheduled job refreshes, `all` builds everything downstream |
| `--defer-to` | Resolve unselected model references against another target |
| `--defer-sources-to` | Read managed source data from another target |
| `--plan-from` | Read warehouse state `live`, or from the target's `synced_state` checked against the warehouse first; overrides the target's `plan_from`. See [Planning from synced state](../concepts/project-configuration.md#planning-from-synced-state) |
| `--fail-fast` | Stop on first failure and skip remaining nodes |
| `--ignore-dynamic-grace` | Take over [dynamic models](../concepts/models/dynamic.md#when-a-build-dies) another build holds, without waiting for `[dynamic] heartbeat_grace`. Needs `allow_ignore_grace = true`, else fails with `A719` |
| `--concurrency` | Number of worker connections (default: 1) |
| `--test-timeout <duration>` | Time limit for each unit test the build runs, such as `30s`, or `disabled`; see [Time limits](../concepts/testing-reference.md#time-limits) |
| `--verbose`, `-v` | Show lifecycle SQL inline after each model |
| `--start-cursor` | Override the start cursor, typed from the selected incremental models' cursor type; fails with `S303` if the selection mixes timestamp and integer cursors. With no cursor model selected, an integer value is read as an integer cursor and anything else as an ISO timestamp. Loaders get it as `ctx.cursor_value`; a loaded source whose loader declares no `cursor_column` fails the build before it starts |
| `--end-cursor` | Override the end cursor, typed the same way as `--start-cursor` |
| `--start-cursor-ts` | Override start cursor for timestamp incremental models (ISO format); each model fits the window to its own [`cursor_start`](../concepts/incremental.md#explicit-cursor-windows) |
| `--end-cursor-ts` | Override end cursor for timestamp incremental models (ISO format) |
| `--start-cursor-int` | Override start cursor for integer incremental models |
| `--end-cursor-int` | Override end cursor for integer incremental models |
| `--load` | Explicitly load managed sources before building |
| `--no-load` | Run no source loaders; selected managed sources are still audited |
| `--reload` | Reload managed sources from scratch: each table is rebuilt from what its loader returns, with `ctx.is_reload` `True` and `ctx.cursor_value` `None` |
| `--selection-diagnostics` | Warn when a selected model will build on changed upstream models that are not selected; see [Selection and staleness](../concepts/planning/selection-and-staleness.md) |
| `--manifest` | Generate `target/manifest.json` with plan-aware project metadata |
| `SELECTOR ...` | Positional selectors, the same as `--select` |
| `--select`, `-s` | Select specific models, or unit tests by name (`test:<name>`); selecting only unit tests runs them without building models |
| `--exclude` | Exclude specific models |
| `--server`, `--location-id`, `--ca-cert` | Read the runs that [`run:`, `failed:` and `skipped:`](../concepts/selectors.md#selecting-from-a-past-run) name from this server's runs of the location, with your [`sqb login`](login.md) session, instead of the local Recall history |
| `--warehouse <name>` | Snowflake warehouse for this invocation; overrides the target's `build` [warehouse group](../concepts/adapters/snowflake.md#command-group-warehouses) and the connection warehouse |

## Fast iteration

Use `--no-tests` and `--no-audits` to skip validation when you only want to materialize models:

```bash
sqb build --no-tests --no-audits
```

This replaces the former `sqb run` command. The full lifecycle (tests + audits) is always the default; skip flags opt out of specific phases when you need speed.

## Building only what changed

`--changed` builds the selected models and seeds that changed since they last built, and what
they reach downstream. From the command line only definition changes count by default, and a change
stops at models that another scheduled job refreshes:

```bash
sqb build --changed
```

```
Counting: definition (source data not counted) · reach: job
Changed: 4 of 8 selected models and seeds run; 1 unchanged and 3 held back are skipped.
```

Preview it with `sqb plan --changed`, which lists each node under Changed, Downstream of changes or
Held back with the reason. Add `--verbose` to a build to print the same reasons.

### What counts as a change

| Kind | Counts when | Example |
|------|-------------|---------|
| `definition` | Its SQL, config, hooks, contract or a function it calls changed, or an upstream was rebuilt with such a change | Edited `stg_orders.sql` |
| `source_data` | A source it reads has a different [freshness](../concepts/sources.md#source-freshness) value, or an upstream was rebuilt with new data only | New rows raise `MAX(loaded_at)` |

Pick the kinds on the command line or in `sqlbuild_project.toml`:

```bash
sqb build --changed=definition               # the default
sqb build --changed=source_data              # new source data only
sqb build --changed=definition,source_data   # both
```

```toml
[changes]
counts = ["definition"]   # add "source_data" to count new source data
reach = "job"             # or "all"
```

Without `[changes] counts`, the default depends on how the build starts:

| Build | Counts by default |
|-------|-------------------|
| `sqb build --changed` and `sqb plan --changed` | `definition` |
| A job's run with `settings={'changed': True}`, started by a schedule, a sensor or by hand | `definition` and `source_data` |

`[changes] counts` sets both, and a list after `--changed=` or in the job's settings overrides it.

Write the kinds with `=`: `sqb build --changed definition` reads `definition` as a selector.

A model or seed always runs, whatever counts, when:

| Reason | Example |
|--------|---------|
| It has no successful build on record | A new model |
| Its last build did not finish | The build was killed or failed after the model started writing |
| Its relation is missing, or `--full-refresh` or a cursor override applies | `sqb build --changed --full-refresh` |
| The planner must rebuild it for a reason other than an edit to its definition | A renamed model |
| What it reads can't be listed | SQL that reads relations not declared as sources or models, or a Python asset upstream |
| An upstream needs to run, even when it is not selected | `sqb build customer_orders --changed` runs `customer_orders` until a changed `stg_orders` is built |

### How far a change reaches

With `--reach job`, the default, a change runs everything downstream until it reaches a model that
belongs to a scheduled job without the changed model. That job's next run refreshes it, so the
model is held back:

```
 staging_daily_job (schedule)           finance_daily_job (schedule)
 stg_orders* ─▶ int_orders ✓ ──────────▶ fct_revenue ⏸ ─▶ rpt_pnl ⏸
      │
      └──▶ orders_export ✓  (in no scheduled job)
```

- A job counts when a schedule, calendar or sensor starts it, directly or through its
  group, for the target you build. A job nothing starts counts as no job.
- A model held back by one job runs if another job that holds the change also contains it.
- A model that reads a held-back model is held back too. Unchanged parents never hold a model back.
- A job never holds back its own models while it runs: a scheduled run, or a build that selects the
  job, such as `sqb build finance_daily_job --changed`.
- With no scheduled jobs, everything downstream runs.

`--reach all` builds everything downstream of a change. `--reach` without `--changed` is refused.

### In a scheduled job

Set `settings={'changed': True}` to count definition and source data changes, or what
`[changes] counts` sets, or name the kinds, such as `settings={'changed': ['definition']}`. A
sensor on new source data therefore still rebuilds its job's models. A job's run builds every
changed model it selects, whatever its `reach` setting. Skipped models count as successful nodes
of the run.

A model that runs under `--changed` plans exactly as in a plain build: its
[`replay_on_change`](../concepts/planning/replay-decisions.md) policy still decides how much
history an incremental model reprocesses. A model that runs only because an upstream was rebuilt
takes its normal incremental step.

Every build, with or without `--changed`, records what each model and seed read in
`_sqlbuild_consumption` in its target schema, so the build needs permission to create and insert
into that table. [`sqb janitor`](janitor.md) keeps the newest
`direct_state_history_versions` builds of each relation.

Limitations:

- A source is compared only through its freshness value. A change that doesn't move it, such as an
  update that keeps the old `loaded_at`, isn't seen. With `source_data` counted, a source without
  freshness configuration counts as changed on every build.
- SQL that depends on the time, such as `current_date`, or on random values never counts as changed.
  Build those models without `--changed`.
- Two builds of one model less than 5 seconds apart can't be ordered, so its downstream models run
  on the next `--changed` build.
- When the record of an upstream's earlier build has been pruned, SQLBuild can't tell a definition
  change from new data, so the upstream counts as changed.

## Execution order

1. Managed sources are loaded (unless `--no-load`, which audits their existing data instead)
2. Selected seeds are loaded
3. Source audits run before their dependent models (unless `--no-audits`); with `--no-load`, or for a source selected by name, a source no model reads is audited at the end
4. SQL unit tests run before their target model (unless `--no-tests`)
5. Models are materialized in DAG topological order
6. Error-severity audits run against the staging table before promotion to the target (unless `--no-audits`)

A resource with an attached audit also waits for every other model, seed, or table function that
audit reads, so the audit can gate the resource like its other audits. See
[Audits that read other resources](../concepts/audits.md#audits-that-read-other-resources).

## Output

```
Execution  sqb build  (concurrency: 1)

   1/17  source    raw__customers                                        OK     0.05s  rows=5
   2/17  source    raw__orders                                           OK     0.03s  rows=10

   3/17  seed      waffle_types                                          OK     0.03s
   7/17  view      stg_orders                                            OK     0.04s
           test      test_stg_orders                                     PASS
             expect  expected stg_orders                                 PASS
             expect  assertion order_ids_are_not_null                    PASS
           audit     not_null (order_id)                                 PASS
           audit     unique (order_id)                                   PASS
           audit     not_null (customer_id)                              PASS
           audit     relationships (waffle_type_id)                      PASS
           audit     accepted_values (status)                            PASS
  13/17  table     hourly_order_activity  (delete_insert)                OK     0.24s
         5 batches (1d)    range 2026-03-31T09:00:00 → 2026-04-04T14:00:00    8 rows
           audit (d) orders_placed_is_non_negative                       PASS  5/5
           audit (d) not_null (activity_hour)                            PASS  5/5
           audit (f) orders_placed_is_non_negative                       PASS
           audit (f) not_null (activity_hour)                            PASS

Checks  PASS=82  WARN=0  FAIL=0  INSUFFICIENT=0  TOTAL=82
✓ Completed successfully  PASS=17  WARN=0  FAIL=0  SKIP=0  TOTAL=17  (2.13s)
```

Each resource prints one numbered row when it finishes, followed by its tests and audits; a seed's
audits sit under the seed's row. After the run, `sqb build` prints warnings, failures, resources
that did not run, skipped resources and a `Failed (N):` list with one line per failure: each failed
resource, then each failed test and audit. Then come two count lines:

| Line | Counts |
| --- | --- |
| `Checks` | The tests and audits that ran. Shown when there was at least one. |
| Completion line | The resources, as the numbered rows count them. Always last. |

`sqb build --json` reports the same counts in `summary`, in three groups: `nodes` (the completion
line, Python checks included), `tests` and `audits` (together, the `Checks` line). Each group has
`pass_count`, `warn_count`, `fail_count`, `timeout_count`, `skip_count`, `ignored_count`,
`insufficient_count`, `not_run_count` and `total_count`.

Rows for
individual warehouse statements and for steps inside a resource, such as `Create staging relation`,
`Promote relation`, `loader callable`, or audit evaluation, appear only with `sqb --debug build`.
Without `--debug`, a statement that is still running after 30 seconds prints a `RUNNING` row every
30 seconds, with its elapsed time and, when the warehouse reports one, its query ID. A failed
statement or step still prints its `FAIL` row.

When output isn't a terminal, as in CI logs or a worker's captured output, a node that runs for
more than 30 seconds also brings one line naming the nodes still running, longest first, with the
rows a loader or microbatch model has written so far where it reports them:

```
… still running (3)  stg_inventory 2m10s · stg_shipments 1m50s · raw_events 1m05s (48,210 rows)
```

It names up to three nodes and counts the rest as `+N more`. While nodes keep running it repeats
after 1 minute, then 2 minutes, then every 5 minutes. A terminal shows its live view instead.

## Deferred builds

Use `--defer-to` to resolve unselected model references against another target. This lets you build a subset of models in dev while referencing production tables for everything else:

```bash
sqb build fact_orders --defer-to prod
```

No `manifest.json` is required. `--defer-to` selects only the namespace used for unselected
references. SQLBuild resolves those relations through the active target's sole physical
connection and never opens the deferred target's connection. The deferred namespace must be
visible and readable through the active connection; deferral is not a cross-account,
cross-server, or cross-file transfer mechanism.

## Failure behavior

When a model fails:
- Downstream models are automatically blocked and skipped
- Staging/delta tables are retained for inspection
- Failure details show the model name, failed phase, and error message

Each skipped row says why it was skipped, such as `SKIP     upstream raw_orders failed`,
`upstream raw_orders timed out` or `audit not_null on source raw_payments failed`. The `Skipped`
section groups them by cause, largest first, with up to three names each:

```
Skipped (7):
  5  upstream raw_orders failed: stg_orders, int_orders, fct_orders, +2 more
  2  audit not_null on source raw_payments failed: stg_payments, order_codes
```

It shows the ten largest causes and folds the rest into one line; `--json` lists every skipped
resource with its reason.

A failed audit with `error` severity names the audit, its column and what it found, then what
happened to the target:

```
error     [R006] unique (order_id) found 25 rows, severity error; target table not replaced
```

A model that exceeds its [`max_duration`](../concepts/models/configuration.md#execution-time-limit)
fails with `C417`. The failure states the elapsed time, the limit and where it was set, whether
cancelling its running statement was confirmed, and the query IDs SQLBuild saw; downstream models are
skipped as for any other failure. Its row shows `TIMEOUT`. Timed-out models are counted under
`TIMEOUT=` on the completion line and timed-out unit tests on the `Checks` line, and neither is
counted under `FAIL=` (`PASS=1  WARN=0  FAIL=0  TIMEOUT=1  SKIP=1  TOTAL=3`). The `--json`
summary counts them the same way, under `timeout_count`. A timeout is a failure for the exit code:
the build exits non-zero and its JSON `status` is `failed`.

A singular audit whose references don't all exist in the target is not run. Its row shows
`NOT RUN`, the `Checks` line counts it under `NOT_RUN=` (shown only when there is one) and in no
other count, and a `Not run` section names what each one reads that is missing. In `--json`
output, `summary.audits.not_run_count` counts them. The build still succeeds; see
[Singular audits](../concepts/audits.md#singular-audits).

## Limits

A target's [`execution_limits`](../concepts/project-configuration.md#execution-limits) cap a whole
build, and a model's [`max_duration`](../concepts/models/configuration.md#execution-time-limit) caps
one model.

### Model limit

When the build would run more models than `max_models`, the build stops before any clone, load or
model runs, and says that nothing in the warehouse changed. `sqb plan` has no limit, so use it to
check a broad selection.

### Duration limit

`max_duration` covers planning and the build. At the deadline SQLBuild starts no more work and
cancels the statements still running. Where the warehouse has a statement time limit, each
statement also gets only the time that remains.

| Adapter | Warehouse statement limit | Cancellation at the deadline | Longest accepted duration |
|---------|---------------------------|------------------------------|---------------------------|
| Snowflake | `STATEMENT_TIMEOUT_IN_SECONDS` per statement | Driver cancel request for the running query | 7 days |
| DuckDB, MotherDuck | None | Connection interrupt | About 24 days |
| PostgreSQL | `SET LOCAL statement_timeout` inside transactions; statements outside a transaction rely on cancellation | Driver cancel (`cancel_safe`) | About 24 days |
| BigQuery | Job timeout (`job_timeout_ms`) on each query job | `jobs.cancel`; reported as requested, not confirmed | About 24 days |
| Databricks | `STATEMENT_TIMEOUT` session setting, capped at 48 hours | Cursor cancel; reported as requested, not confirmed | About 24 days |
| SQL Server | None; the driver's query timeout is process-wide | Driver cancel | About 24 days |
| SQLite | None | Connection interrupt | About 24 days |

A duration timeout can come after earlier models finished, so its error says that warehouse changes
may already have been made. A custom adapter that can't cancel a running statement can't be used
with `max_duration`.

### Per-item time limits

Unit test, scenario and model limits (`test_timeout`, `scenario_timeout` and a model's
`max_duration`) count running time only, from the item's first warehouse statement. Rollback and
cleanup always run and don't count. Where a warehouse reports queueing separately, queued
time doesn't count:

| Adapter | How the item limit is enforced | Queued time |
|---------|--------------------------------|-------------|
| Snowflake | `STATEMENT_TIMEOUT_IN_SECONDS` per statement, with a client-side backstop after a grace margin of half the limit (at least 30 seconds) | Excluded by the warehouse limit; the backstop counts it |
| DuckDB, MotherDuck | Connection interrupt at the limit | Not applicable |
| PostgreSQL | `SET LOCAL statement_timeout` inside transactions; cancellation at the limit | Lock waits count |
| BigQuery | `jobs.cancel` at the limit; no job timeout, because a job timeout counts from job creation | Excluded: the clock stops while a job is pending |
| Databricks | `STATEMENT_TIMEOUT` session setting and cursor cancel | May count |
| SQL Server | Driver cancel at the limit | Lock waits count |
| SQLite | Connection interrupt at the limit | Waits for the write lock count |

When limits nest, such as a model's unit tests inside its own limit, the earliest deadline applies.
After a timeout, SQLBuild checks the connection and replaces it if it is no longer usable.

## Fingerprints

After a successful build, SQLBuild writes version identities to `_sqlbuild_fingerprints` in the target schema. These are used on subsequent runs to detect changes and skip unchanged work. A build writes a row only for a resource whose identity differs from its latest row, so a build that changes no definitions writes none. In a project with model migration history, every build writes a row for each resource it builds. See [Planning and Change Detection](../concepts/planning.md) for details.

A fingerprint write that hits a lock or serialization conflict with a concurrent writer is tried
up to 10 times with backoff. Any other error, such as a missing permission, is not retried.

When SQLBuild can't write a model's, seed's or function's fingerprint, that resource fails with
`R010`, even though it was built. Its downstream resources are skipped and the build exits non-zero:

```
error     [R010] fingerprint write failed for model 'orders': ConstraintException: ...
```

The next build reruns the resource, including `sqb build --changed`, because no current fingerprint
records it.

## Run records

Every build that runs nodes, and every `sqb seed`, appends a `started` row to `_sqlbuild_runs`
before its first node runs, and a `finished` row with its status and node counts when it ends. It
writes both rows to every schema the run writes to: the schemas of the models and seeds it builds,
its SQL functions and the sources it loads, fixed from the plan before anything runs. The rows in
each schema carry the same run ID, so a role that can build in a schema can also record the run
there, with no other grants. A run that writes to any schema never writes these rows anywhere
else, such as the target's default schema.

A run whose nodes write no relation, such as one that only runs Python assets or checks, has no
schema of its own. It records where SQLBuild keeps
[its own tables](../concepts/project-configuration.md#sqlbuilds-own-tables-without-a-target-schema)
instead, where audit results go.

A run's status is its `finished` row, in any of its schemas. A run with only `started` rows was
killed or crashed. A synced code location will merge the rows of every schema by run ID and show
runs it did not start.

Each row records the command, its selection as typed, the jobs it names, the target, the
warehouse user, the `sqb login` identity if you're signed in, the operating-system user, the
machine name, the SQLBuild version and the Git commit. Of `--vars` it records only the names,
never the values. Set `[settings] record_run_host = false` to leave out the machine name.

Recording a run never fails the build: if a row can't be written to a schema, the build prints a
warning naming that schema's table and carries on, and the run's other schemas still record it.

## Runtime artifacts

Build writes executed lifecycle SQL to `target/run/models/`. These files contain the actual SQL that was executed, including resolved cursor bounds and runtime substitutions.
