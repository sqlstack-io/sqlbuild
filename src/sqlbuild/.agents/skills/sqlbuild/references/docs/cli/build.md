<!-- generated-by: sqlbuild skills -->

# sqb build

> Compile, plan, and execute the selected build lifecycle.

Online: https://sqlbuild.com/docs/cli/build/

## Contents

- Usage
- Global options
- Flags
- Building only what changed
- Execution order and output
- Limits
- Failure codes
- Warehouse connections
- Fingerprints and artifacts

Compiles, plans, and executes the selected build lifecycle—sources, seeds, tests, models, audits,
and Python checks. Pass `--no-tests --no-audits` when iterating quickly.

## Usage

```bash
sqb build [SELECTOR ...] [flags]
```

Positional `SELECTOR` arguments work like `--select` and can be combined with it.

## Global options

Available on every `sqb` command (`--project-dir`, `--no-color`, and `--debug` go before or after
the subcommand, except before `dbt` so `sqb dbt` forwards trailing `--project-dir` to dbt;
`--version` goes directly after `sqb`):

| Option | Description |
| --- | --- |
| `--project-dir <path>` | Project directory (default: current directory) |
| `--no-color` | Disable color output |
| `--debug` | Print detailed progress, executed SQL, and diagnostics to stderr (implies `--verbose`) |
| `--version`, `-V` | Print SQLBuild version |

## Flags

| Flag | Description |
| --- | --- |
| `--target <name>` | Override the active/default target |
| `SELECTOR ...`, `--select`, `-s`, `--exclude` | Select or exclude models, Python nodes, or unit tests (`test:<name>`) |
| `--no-tests`, `--no-audits` | Skip SQL unit tests or audits (`sqb build` never runs [Python tests](test.md#python-tests)) |
| `--no-functions` | Create no functions; models call the ones already in the warehouse ([Building without functions](#building-without-functions)) |
| `--ignore-audit-failures`, `--no-ignore-audit-failures` | Override `ignore_audit_failures` ([Ignoring audit failures](../concepts/audits.md#ignoring-audit-failures)); incompatible with `--no-audits` |
| `--no-python`, `--no-load`, `--load`, `--reload` | Control read-side Python assets and managed source loading (`--reload` passes `ctx.is_reload=True`) |
| `--no-sql-analysis`, `--no-cache` | Disable SQL analysis or bypass compile cache |
| `--discover` | Run `@discover` functions live for this invocation ([Discovered nodes](../concepts/python-nodes/discovered-nodes.md)) |
| `--full-refresh` | Drop and rebuild selected models (unless `full_refresh false`) |
| `--allow-type-change-rebuild` | Let loads, loaders and sinks rewrite a table whose column changes to a type the warehouse can't change in place ([When a column's type changes](../concepts/models/sinks.md#when-a-columns-type-changes)); an ad-hoc server run needs `run.rewrite_history` |
| `--no-job-settings` | Ignore job-level settings when selecting named jobs ([Jobs](../concepts/orchestration/jobs.md#settings-when-a-build-names-a-job)) |
| `--changed[=definition,source_data]`, `--reach job\|all` | Build only changed nodes and their downstream ([Building only what changed](#building-only-what-changed)) |
| `--defer-to <target>`, `--defer-sources-to <target>` | Resolve unselected models or managed source reads against another target (through the active target's connection) |
| `--plan-from live\|synced_state` | Override target's [`plan_from`](../concepts/project-configuration.md#planning-from-synced-state) |
| `--fail-fast` | Stop on first failure |
| `--concurrency N` | Set how many nodes run at once (default `1`). Discovered items in the SQL build share it, so a `max_parallel` above it adds nothing; items a loader needs run before the build, up to their `max_parallel` ([Concurrency](../concepts/concurrency.md#python-assets-in-a-run)) |
| `--test-timeout <duration>` | Per-unit-test timeout or `disabled` ([Time limits](../concepts/testing-reference.md#time-limits)) |
| `--ignore-dynamic-grace` | Take over paused [dynamic models](../concepts/models/dynamic.md#when-a-build-dies) early (needs `allow_ignore_grace = true`, else `A719`) |
| `--start-cursor`, `--end-cursor` | Cursor bounds typed from selected models (fails `S303` on mixed types; also sets loader `ctx.cursor_value`/`ctx.cursor_end`; a loader without `cursor_column` loads everything; fails `P001` when no selected node uses a cursor and no selected Python asset, which can read the window, runs on the target) |
| `--start-cursor-ts`, `--end-cursor-ts`, `--start-cursor-int`, `--end-cursor-int` | Typed timestamp (ISO) or integer cursor overrides ([Explicit cursor windows](../concepts/incremental.md#explicit-cursor-windows)) |
| `--selection-diagnostics` | Warn when selected models depend on unselected changed upstreams ([Selection and staleness](../concepts/planning/selection-and-staleness.md)) |
| `--manifest`, `--verbose`, `-v`, `--json` | Write `target/manifest.json`; show inline SQL; emit structured JSON |
| `--server`, `--location-id`, `--ca-cert` | Resolve [`run:` / `failed:` / `skipped:`](../concepts/selectors.md#selecting-from-a-past-run) selectors against a server via [`sqb login`](login.md) |
| `--no-inherit` | Select a past run's nodes without [starting from its settings](../concepts/selectors.md#starting-from-the-runs-settings) |
| `--warehouse <name>` | Name of a warehouse of the selected target to run this build on; overrides model, job, and `build_warehouse` warehouses and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |
| `--query-tag <text>` | Your own text in the tag of every statement this build's SQL nodes send; overrides model and job `query_tag` ([Adding your own text to a build's tags](../concepts/observability.md#adding-your-own-text-to-a-builds-tags)) |

## Building only what changed

`--changed` runs only selected models and seeds that changed since their last build, plus
downstream dependents up to `--reach`:

```bash
sqb build --changed                             # default: definition changes, reach=job
sqb build --changed=definition,source_data      # include source freshness changes
sqb build --changed --reach all                 # don't stop at other scheduled jobs
```

Configure project defaults in `sqlbuild_project.toml`:

```toml
[changes]
counts = ["definition"]   # or ["definition", "source_data"]
reach = "job"             # or "all"
```

| Kind | Triggers when |
| --- | --- |
| `definition` | SQL, config, hooks, contract, a called function, or an attached audit changed (default for CLI) |
| `source_data` | A source's [freshness](../concepts/sources.md#source-freshness) changed (included by default for scheduled jobs with `settings = { changed = true }`) |

Write kinds with `=` (`--changed=definition`, not `--changed definition`). Preview decisions with
`sqb plan --changed`.

- **Always runs:** New models, models whose last build failed mid-write or whose relation is
  missing, `--full-refresh` / cursor overrides, renamed models, models with unresolvable inputs or
  upstream Python assets, and models whose unselected upstream still needs to build.
- **Audits:** A model runs again for its checks when an attached audit changed: a SQL audit's
  body, an audit factory's cases, or a helper the factory imports. Docstring edits don't count,
  and builds with `--no-audits` don't compare audits. Models reading it run only if something else
  changed. An incremental model with no new input rows still records the audits it ran. A server
  plan from the synced copy sees that record only after the location's next full sync, within 5
  minutes, so a run started before then may run that model's audits once more.
- **Reach (`--reach job` default):** Stops propagating downstream at a model owned by another
  scheduled job (schedule, calendar, or sensor) unless the current job also owns it. `--reach all`
  builds every downstream model.
- **Python assets:** A selected read-side asset runs when a model it reads runs. An asset whose
  models are all unchanged or held back is skipped and keeps its last output.
- **Limitations:** Sources are compared by freshness only (sources without freshness always count
  as changed when `source_data` is enabled); time-dependent (`current_date`) or random SQL never
  looks changed. Builds record inputs in `_sqlbuild_consumption` (pruned by `sqb janitor`).

## Execution order and output

1. Load managed sources (unless `--no-load`, which audits existing source data).
2. Load selected seeds and run source audits.
3. Run SQL unit tests before their target models, unless `--no-tests` or `run_tests = false` in the job, the target or `[settings]` turns them off ([Skipping SQL unit tests](#skipping-sql-unit-tests)). The plan's `SQL unit tests` line names what decided.
4. Create functions and materialize models in topological order, unless `--no-functions` or `build_functions = false` leaves functions to the warehouse ([Building without functions](#building-without-functions)); error-severity audits gate staging promotion.

Each finished resource prints one numbered row with its tests and audits, followed by any failures,
grouped skip reasons, a `Checks` count line (tests + audits), and a final resource completion line.
With `--json`, `summary` reports the same counts under `nodes`, `tests`, and `audits`. In non-TTY
logs, long-running nodes emit periodic progress lines.

- **On failure:** Downstream models are skipped with their cause; staging/delta tables remain for
  inspection; timed-out resources fail with `C417` and are counted under `TIMEOUT=`.
- **Singular audits** over several relations run as soon as those relations are built; a failing
  `error` audit skips the models built from all of them
  ([Singular audits](../concepts/audits.md#singular-audits)). Those referencing relations missing
  from the target show `NOT RUN` and do not fail the build.

### Skipping SQL unit tests

Set `run_tests = false` where another step already runs SQL unit tests, such as a deployed target
whose CI runs `sqb test` on every change. To skip them in one target's builds:

```toml
[targets.prod]
run_tests = false
```

To skip them by default and run them in one target:

```toml
[settings]
run_tests = false

[targets.dev]
run_tests = true
```

A target without `run_tests`, including a target added later, inherits the `[settings]` value. The
first level that sets it decides:

| Level | Setting |
| --- | --- |
| Command line | `sqb build --no-tests` |
| Job | `run_tests` in the job's `[settings]` ([Job settings](../concepts/orchestration/jobs.md#settings-when-a-build-names-a-job)) |
| Target | `[targets.<name>] run_tests` |
| Project | `[settings] run_tests` in `sqlbuild_local.toml`, then `sqlbuild_project.toml` |
| Default | `true` |

When a level sets it, the plan's `SQL unit tests` line and the `run_tests` key in `sqb plan --json`
show the value and the level that set it. `sqb test` always runs the tests it selects.

### Building without functions

Set `build_functions = false` on deployed targets where one
[functions job](../concepts/functions.md#functions-in-a-build) creates functions and every other
build only calls them. A build under `false` creates no functions, and its models call the ones
already in the warehouse:

```toml
[targets.prod]
build_functions = false
```

The first level that sets it decides:

| Level | Setting |
| --- | --- |
| Command line | `sqb build --no-functions` |
| Job | `build_functions` in the job's `[settings]` ([Job settings](../concepts/orchestration/jobs.md#settings-when-a-build-names-a-job)) |
| Target | `[targets.<name>] build_functions` |
| Project | `[settings] build_functions` in `sqlbuild_local.toml`, then `sqlbuild_project.toml` |
| Default | `true` |

When a level sets it, the plan's `Functions` line and the `build_functions` key in
`sqb plan --json` show the value and the level that set it.

- A job whose `select` names functions while `build_functions` is `false` for it fails
  `sqb compile` with `D017`. So does `sqb build --select` naming functions while the target or
  project sets `false`. `--no-functions` is never refused.
- A model that calls a function missing from the warehouse fails with `N010`.
- DuckDB and MotherDuck still register Python functions on each connection of the build.

## Limits

Target [`execution_limits`](../concepts/project-configuration.md#execution-limits) cap whole
builds; a model's [`max_duration`](../concepts/models/configuration.md#execution-time-limit) caps
one model.

### Model limit

If a build would execute more models than `max_models`, it stops before running anything (no
warehouse changes). `sqb plan` has no model limit.

### Duration limit

Target `max_duration` covers planning and execution. At the deadline SQLBuild stops starting work,
cancels running statements, and fails the build, waiting up to 5 seconds for
[running Python assets](../concepts/concurrency.md#python-assets-in-a-run):

| Adapter | Statement limit | Cancellation | Max duration |
| --- | --- | --- | --- |
| Snowflake | `STATEMENT_TIMEOUT_IN_SECONDS` | Driver cancel | 7 days |
| DuckDB, MotherDuck, SQLite | None | Connection interrupt | ~24 days |
| PostgreSQL | `SET LOCAL statement_timeout` (in tx) | Driver cancel | ~24 days |
| BigQuery | `job_timeout_ms` on query, copy, and load jobs | `jobs.cancel` (queries) | ~24 days |
| Databricks | `STATEMENT_TIMEOUT` (max 48h) | Cursor cancel | ~24 days |
| SQL Server | None | Driver cancel | ~24 days |

### Per-item time limits

`test_timeout`, `scenario_timeout`, and model `max_duration` count active execution time from the
item's first warehouse statement (cleanup/rollback always runs and is excluded):

| Adapter | Enforcement | Queued / lock time |
| --- | --- | --- |
| Snowflake | `STATEMENT_TIMEOUT_IN_SECONDS` + client backstop | Excluded by warehouse limit |
| DuckDB, MotherDuck, SQLite | Connection interrupt | SQLite write-lock waits count |
| PostgreSQL | `SET LOCAL statement_timeout` + driver cancel | Lock waits count |
| BigQuery | `jobs.cancel` | Excluded while job is pending |
| Databricks | `STATEMENT_TIMEOUT` + cursor cancel + client backstop | Excluded on SQL warehouses; counts on clusters |
| SQL Server | Driver cancel | Lock waits count |

When limits nest, the earliest deadline wins.

## Failure codes

Every failed node has an error code. It appears as `error_code` in `sqb build --json` and on the
node's failed event in [Recall](../concepts/observability/recall.md). A model failing in one of
its phases has that phase's `R` code; other failures have one of these:

| Code | Meaning |
|---|---|
| `N001` | The node's own work failed, such as a loader, Python node or load table error, or its warehouse couldn't be switched. An error that carries its own code keeps it. |
| `N002` | The node's resource type is unknown, or it is the placeholder of a discovered set that has never found items. |
| `N003` | The build has no entry for the model. |
| `N004` | The model's custom materialization isn't registered. |
| `N005` | A source the node reads failed its freshness check. |
| `N006` | An incremental model planned as a first build already exists, so it was left unchanged. |
| `N007` | An upstream the node reads is outside this run and has never built successfully. Build both with `--select +<node>`. |
| `N008` | `sqb clone` found the origin relation is a view where the project builds a table. Build it in the origin target first. |
| `N010` | The model directly calls a function the build excludes or doesn't create under `build_functions = false`, and the function doesn't exist in the warehouse. Build the function first, or run the job that builds functions. |
| `N011` | The load identity can't write the load's destination, or a sink's connection can't write the sink's, as its catalog shows before the run: the message names the role or user, the table and the missing privilege ([loads](../concepts/python-nodes/loaders.md#checked-before-the-run), [sinks](../concepts/models/sinks.md#building-sinks)). |
| `N012` | A Python node ran, but SQLBuild couldn't record its result, so the node fails and the nodes downstream of it skip. The message names the warehouse error. Build the node again once the warehouse accepts writes. |
| `N014` | You named the sink, as `sink:<model>.<sink>`, `kind:sink`, through a job or with `failed:<id>`, but its model failed in the same run, an end-of-build error audit on the model failed, or a failure upstream held it back, so it couldn't deliver. The message names the model or audit and why. |
| `N015` | Two sinks resolve to one table once their connections show the destination's existing tables, or would once either creates its table, though compile saw two, so neither delivers. The message names both sinks and the table, or both tables when neither exists yet ([sinks](../concepts/models/sinks.md#building-sinks)). |
| `N016` | A ClickHouse `replace` sink would drop a column its model no longer has, but the table's sort, primary, partition or sampling key, or another column, uses it, so the sink doesn't deliver and the table stays as it was. `sqb plan` reports it as an error. The message names the column, what uses it and the fix ([sinks](../concepts/models/sinks.md#clickhouse-tables-another-tool-made)). |

Two codes are build warnings rather than node failures. They appear under `warnings` in
`sqb build --json`, in the build's `Warnings:` section, and as warning diagnostics in Recall:

| Code | Meaning |
|---|---|
| `N009` | The build couldn't record the fingerprints of models it rebuilt unchanged. Their results are unaffected; they show as behind until a later build records them. |
| `N013` | Every node succeeded, but the build couldn't apply the retention settings it converges at the end, even after reconnecting once. The message names the warehouse error. The next successful build applies them. |

## Warehouse connections

A build checks a warehouse connection with `SELECT 1` before reusing it when its last node
failed, a time limit interrupted its statement, or it sat unused for a minute or more. A
connection that doesn't answer is rolled back, then replaced, and the build logs a warning that
it replaced one. Work after the nodes, such as end-of-build audits, fingerprint writes and
retention, uses the same check.

## Fingerprints and artifacts

- **Fingerprints:** Every successful build records each built resource's version identity in
  `_sqlbuild_fingerprints` for change detection ([Planning](../concepts/planning.md)). A changed
  model writes its row as it finishes, and a failure to write it fails the model with `R010` and
  skips dependents. Models rebuilt unchanged are written together at the end of the build; if
  that write fails, the build warns with `N009`.
- **Artifacts:** Executed lifecycle SQL is written to `target/run/models/`.

### Run records

Builds and `sqb seed` append `started` and `finished` rows to `_sqlbuild_runs` in every schema
they write to (or, for a run that writes no relation, the schema of
[SQLBuild's own tables](../concepts/project-configuration.md#sqlbuilds-own-tables-without-a-target-schema)), recording command, target,
selection, user, SQLBuild version, Git commit, and `--vars` names (never values; disable hostname
with `[settings] record_run_host = false`). Recording failures warn without failing the build.
A target with a `loader_connection` records no runs in its sources' schemas, which the loader role
owns.
