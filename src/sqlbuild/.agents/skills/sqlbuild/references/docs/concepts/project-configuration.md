<!-- generated-by: sqlbuild skills -->

# Configuration reference

> Every key in sqlbuild_project.toml and sqlbuild_local.toml.

Online: https://sqlbuild.com/docs/concepts/project-configuration/

## Contents

- sqlbuild_project.toml
- Targets
- Env file
- Defaults
- Constants
- Path defaults
- Settings
- Rules
- Scopes
- References
- Project variables
- Janitor
- Migrations
- Dynamic
- Scenario
- Testing
- Git
- Review
- Changes
- Job concurrency limits
- dbt
- Skills
- Project layout
- sqlbuild_local.toml

Every key in `sqlbuild_project.toml` (committed) and `sqlbuild_local.toml` (gitignored per-developer
overrides). For a guided walkthrough, see [Set up a project](../project-setup.md). Macro, constant,
and enum visibility is determined by folder placement rather than TOML; see [Declaration Scopes](declaration-scopes.md).

## sqlbuild_project.toml

```toml
name = "waffle_shop"
adapter = "duckdb"
default_target = "dev"

[connections.local]
database = "waffle_shop_control.duckdb"

[settings]
default_audit_severity = "warn"

[defaults]
materialized = "table"

[constants]
collection_rendering = "value_list"

[targets.prod]
connection = "local"
schema = "prod"

[targets.dev]
connection = "local"
schema = "dev"

[path_defaults.staging]
materialized = "view"
```

### Top-level fields

| Field | Required | Description |
| --- | --- | --- |
| `name` | Yes | Project name |
| `adapter` | Yes | `duckdb`, `motherduck`, `snowflake`, `bigquery`, `databricks`, `postgres`, `sqlite`, `sqlserver`, or `clickhouse` ([Adapters](adapters.md)) |
| `default_target` | No | Default target name when none is selected ([Selecting a target](#selecting-a-target)) |
| `env_file` | No | Provider settings/secrets file loaded at startup (default `.env`; `""` disables; see [Env file](#env-file)) |
| `config_dir` | No | Folder holding connections, targets, defaults or rules split out of this file ([Configuration folder](project-config-folder.md)) |
| `extra_paths` | No | Additional allowed paths at the top level or directly inside `sql/` or `python/` ([Project layout](#project-layout)) |
| Any other key | — | Must be a section such as `[settings]`, `[targets]`, `[rules]` or `[format]`; a key SQLBuild doesn't read fails with `D001`, which names it with its file and line |

### Named connections

Define reusable connections under `[connections.<name>]` (endpoint, auth, compute) and reference
them from `[targets.<name>]` (authoritative `database`, `schema`, variables, policy):

```toml
[connections.warehouse]
account = "my_org-my_account"
user = "${ENV:SNOWFLAKE_USER}"
password = "${ENV:SNOWFLAKE_PASSWORD}"
warehouse = "TRANSFORM_WH"

[targets.prod]
connection = "warehouse"
database = "ANALYTICS"
schema = "PROD"

[targets.dev]
connection = "warehouse"
database = "ANALYTICS"
schema = "DEV_ALICE"
```

- When exactly one warehouse connection (a connection without `kind`) exists across project and
  local config, targets omit `connection` to use it automatically. With multiple warehouse
  connections, each target must set `connection` explicitly.
- A single top-level `[connection]` (with no `[connections.*]` and no `[targets]`) acts as the
  default target and supplies `database` and `schema`. Once `[connections.*]` or `[targets]` are
  used, `database` and `schema` on connections are ignored—set them on targets instead.
- Warehouse commands fail with `D001` if no connection is configured (SQLBuild never defaults to an
  implicit `:memory:` DuckDB; declare `database = ":memory:"` explicitly). Offline commands (`compile`,
  `format`, `lineage`, `scope`, `rename`, `mv`, local `test`/`scenario`) work without a connection.

### Warehouse and source connections

A connection's use decides whether it is a warehouse connection or a SQLLoad source connection:

| Connection | Role | Settings |
| --- | --- | --- |
| Referenced by a target (`connection`/`catalog_connection`/`loader_connection`), `[recall]`, or top-level `[connection]`, or any connection without `kind` | Warehouse connection | Adapter-specific settings ([Adapters](adapters.md)); optional `kind` must match `adapter` |
| Any other connection with `kind` | Source connection (for loads and `@loader`) | SQLLoad settings for `kind` (`postgres`, `s3`, `gcs`, `filesystem`, `sftp`, `google_sheets`, `http`, `duckdb`, `motherduck`, `clickhouse`, `snowflake`, `databricks`, `bigquery`). SQLBuild checks these settings at compile time and rejects `kind = "odbc"`. |

```toml
[connections.shop_db]
kind = "postgres"
host = "shop.internal"
dbname = "shop"
user = "${ENV:SHOP_USER}"
password = "${ENV:SHOP_PASSWORD}"

[connections.storefront_api]
kind = "http"
base_url = "https://api.storefront.example"
auth = { kind = "bearer" }
token = "${ENV:STOREFRONT_TOKEN}"
rate_limit = "10/s"
retries = 3
```

HTTP-only keys (`base_url`, `auth`, `headers`, `rate_limit`, `max_in_flight`, `retries`) are
rejected on warehouse connections. Source connections expand and check values on first use.

## Targets

Each `[targets.<name>]` table defines a build environment:

| Field | Description |
| --- | --- |
| `schema` | Build schema for models, snapshots, seeds and functions (required on named targets; supports `"preserve"` or `${CTX:...}`, where `model.name`, `model.schema`, `model.database` and `model.alias` are each node's own) |
| `loader_schema` | Write schema for managed source loaders (defaults to `schema`), and for loaders' own results and fingerprints |
| `default_schema` | Schema for [SQLBuild's own tables](#sqlbuilds-own-tables-without-a-target-schema) and for asset and check [results](python-nodes/overview.md#result-persistence) when `schema` is `"preserve"` or `${CTX:...}`; required then if the project has assets or checks |
| `database` | Model build database |
| `connection` | Warehouse connection name from `[connections.<name>]` |
| `loader_connection` | Warehouse connection every load and loader writes its destination through, including SQLLoad's own tables ([Loader and transformer roles](python-nodes/loaders.md#loader-and-transformer-roles)); defaults to `connection` |
| `connections`, `sinks` | Per-target values for source connections ([Per-target connection values](loading-data.md#per-target-connection-values)); where each [model sink](models/sinks.md) delivers on this target, or `enabled = false` |
| `vars` | Target-specific project variables |
| `defer_sources_to` | Target to read managed sources from ([Source deferral](python-nodes/loaders.md#source-deferral)) |
| `defer_preview_to` | Target [`sqb preview`](../cli/preview.md#reading-unbuilt-upstreams) reads unbuilt upstream models from; builds and plans ignore it |
| `clone` | Clone origin/destination permissions ([Clone policies](#clone-policies)) |
| `missing_migration_origin` | `allow` (default), `require_confirmation`, or `deny` ([Migrations](models/migrations.md#missing-migration-origins)) |
| `warehouses` | Snowflake warehouse names, such as `large = "LARGE_WH"` ([Snowflake](adapters/snowflake.md#command-group-warehouses)) |
| `build_warehouse`, `query_warehouse`, `sync_warehouse` | Name from `warehouses` that each command group runs on ([Snowflake](adapters/snowflake.md#command-group-warehouses)) |
| `concurrency` | Worker limit overriding `[settings] concurrency` ([Target concurrency](#target-concurrency)) |
| `test_run_on`, `scenario_run_on` | `auto`, `local`, or `warehouse` (overrides `[settings]`) |
| `ignore_audit_failures` | Overrides `[settings] ignore_audit_failures` ([Audits](audits.md#ignoring-audit-failures)) |
| `run_tests`, `build_functions` | Override `[settings]` for this target's builds ([Skipping SQL unit tests](../cli/build.md#skipping-sql-unit-tests), [Building without functions](../cli/build.md#building-without-functions)) |
| `plan_from` | `live` (default) or `synced_state` ([Planning from synced state](#planning-from-synced-state)) |
| `pause_dynamic` | Keep Snowflake [dynamic models](models/dynamic.md) suspended between builds (default `false`) |
| `env_file` | Replaces project `env_file` for this target ([Env file](#env-file)) |
| `allow_missing_secrets` | Providers allowed to omit secrets on this target ([Allowed missing secrets](#allowed-missing-secrets)) |
| `control.allow_http_login` | Let commands on this target sign in to a plain-HTTP server (default `false`; project file only) ([Sign in to a plain-HTTP server](../cli/login.md#sign-in-to-a-plain-http-server)) |

Two targets on the same database cannot write managed loaders into the same schema. Every target
must also resolve every enabled model, snapshot, and seed to a distinct relation (`S106`).

### SQLBuild's own tables without a target schema

A target with a single schema keeps SQLBuild's own tables there: audit history
(`_sqlbuild_audit_results`), the [run records](../cli/build.md#run-records) of a run that writes no
relation, Snowflake resource costs (`_sqlbuild_resource_costs`), dynamic model pauses, `sqb diff`
scratch tables and `sqb review` markers. When a target sets `schema = "preserve"` or a per-model
schema template (`"${CTX:model.schema}"`), they resolve to:

| Target configuration | Schema used |
| --- | --- |
| `default_schema` set | `default_schema` |
| Adapter with a default schema (`duckdb` `main`, `postgres` `public`, etc.) | Adapter default schema |
| Otherwise | A command that would write one, such as a build or `sqb audit` recording audit results, fails with `S105` before running; a build with `--no-audits` that writes relations still runs. Set `default_schema` on the target |

When `database` is unset or `preserve`, SQLBuild's own tables use the session's current database
(connection `project`/`catalog`/`database`, or the warehouse default).

### Selecting a target

Precedence (highest first):

1. `--target` on the CLI
2. `target` in `sqlbuild_local.toml`
3. `default_target` in `sqlbuild_project.toml`
4. None (warehouse commands fail with `D001` when named connections are used)

### Target concurrency

Worker limit precedence for `build`, `test`, `audit`, `seed`, `load`, and `scenario test`:

1. `--concurrency` on the CLI
2. For `sqb build`, sum of named jobs' `concurrency` when higher than lower layers
   ([Jobs](orchestration/jobs.md#settings-when-a-build-names-a-job))
3. `[targets.<name>] concurrency`
4. `[settings] concurrency` in `sqlbuild_local.toml`
5. `[settings] concurrency` in `sqlbuild_project.toml` (default `1`)

`sqb clone` follows the same order, with a clone job's `clone.concurrency` in place of named jobs, and defaults to `8` when no layer sets one ([clone](../cli/clone.md)).

Values must be integers >= 1 (`D001` otherwise); [Concurrency](concurrency.md) covers orchestrated run limits.

### Planning from synced state

On Snowflake, set `plan_from = "synced_state"` on a target (or pass `--plan-from synced_state` to
`sqb plan`/`sqb build`) to plan against the catalog synced into the control store
(`.sqlbuild/control.sqlite3` or `SQLBUILD_CONTROL_DATABASE_URL`) rather than describing every table
live. SQLBuild verifies table DDL timestamps against `INFORMATION_SCHEMA.TABLES`, refreshes any
changed tables live, always reads cursor bounds live, and falls back to live planning (with a
stderr notice) when no synced state is available.

### Clone policies

```toml
[targets.prod.clone]
allow_as_clone_origin = true
allow_as_clone_destination = false

[targets.dev.clone]
allow_as_clone_origin = false
allow_as_clone_destination = true
```

Both flags default to `false`. `sqb clone --from prod --to dev` requires origin permission on
`prod` and destination permission on `dev`.

### Execution limits

Cap build scope and durations per target (no limits by default; overridable in
`sqlbuild_local.toml`):

```toml
[targets.dev.execution_limits]
max_models = 125
max_duration = "45m"
test_timeout = "60s"
scenario_timeout = "10m"
remediation = "Review the plan and confirm scope before raising this limit."
```

| Field | Description |
| --- | --- |
| `max_models` | Max models per `sqb build` (checked before execution; does not block `sqb plan`) |
| `max_duration` | Max build wall time (cancels active statements at deadline; see [Limits](../cli/build.md#limits)) |
| `test_timeout`, `scenario_timeout`, `cancel_grace` | Per-test / per-scenario timeout or `"disabled"`, and the Python cancel grace (overrides `[settings]`) |
| `remediation` | Message appended to limit errors |

### Diff limits

```toml
[targets.prod.diff]
max_full_rows = 50_000_000   # positive integer or "unlimited"; default 10,000,000
```

Controls the largest table `sqb diff` compares in full without `--full`, `--bounded`, or
`--schema-only` ([Size guard](../cli/diff.md#size-guard)). Overridable in `sqlbuild_local.toml`.

## Env file

`sqb` loads provider settings and secrets from `.env` (next to `sqlbuild_project.toml`). For each
key the file sets, the file's value wins over the process environment; keys the file doesn't set
come from the environment. Override per project or per target (`""` disables loading; cannot be set
in `sqlbuild_local.toml`):

```toml
env_file = ".env"

[targets.uat]
env_file = "/etc/opt/sqlbuild/sqlbuild.env"
```

- Relative paths resolve from the project root. Explicit `env_file` paths must exist; the default
  `.env` is optional. Group/world-readable files emit a permission warning (`chmod 600`).
- [`sqb recall` reads of the store](observability/recall-clickhouse.md#reading-a-deployments-history-from-a-laptop) run when the target's file is missing.
- Standard dotenv syntax (`KEY=value`, optional `export`, quotes, `#` comments, `$VAR`/`${VAR}`
  expansion outside single quotes; no command substitution). Values are never printed.
- Read when any command or run starts, and before each compile, plan preview and republish of a
  location (`sqb dev`, `sqb location`), so an edited secret applies without a restart.
- When the environment sets a key to a different value than the file, `sqb` prints one line naming
  the key, such as `SNOWFLAKE_PASSWORD: env_file value used; the environment's differs`.
- Each run's log names the file and when it was last modified. Run `sqb debug` to verify which file
  loaded.

### Allowed missing secrets

```toml
[targets.dev]
schema = "dev"
allow_missing_secrets = ["export_bucket"]
```

Lists provider names expected to lack secrets on that target (project file only). Static commands
skip `D012` for those providers and locations show a quiet note instead of a health error; runs
still fail nodes that need those providers. See
[Allowing missing secrets](python-nodes/providers.md#allowing-missing-secrets).

## Defaults

Project-wide defaults under `[defaults]` apply to all models unless overridden by `[path_defaults]`
or `MODEL()`. Unknown keys fail compilation (`D001`):

- **Placement:** `database`, `schema`, `seed_database`, `seed_schema`, `function_database`,
  `function_schema`
- **Functions:** `function_dataframe` (`"polars"` default, or `"pandas"`; see
  [Python table functions](functions.md#python-table-functions))
- **Materialization:** `materialized`, `contract`, `full_refresh`, `replay_on_change`, `tags`
- **Incremental:** `incremental_strategy`, `incremental_mode`, `merge_exclude_columns`, `newest_by`,
  `on_duplicate_keys`, `append_cursor_inclusive`, `lookback`, `unaccounted_partition_policy`
- **Cursors:** `cursor_start`, `cursor_end`, `cursor_watermark_mode`, `cursor_future_action`,
  `cursor_future_max_distance`, `cursor_future_warn_after`, `cursor_start_max_action`, `cursor_start_max_ahead`, `cursor_start_warn_after`
- **Microbatch:** `microbatch_strategy`, `batch_size`, `batch_concurrency`, `max_microbatches`
- **Row diff:** `row_diff_exclude_columns`, `row_diff_tolerances`, `row_diff_sample_rows`,
  `row_diff_sample_seed`
- **Execution:** `max_duration` ([Execution time limit](models/configuration.md#execution-time-limit))

## Constants

```toml
[constants]
collection_rendering = "array"   # "value_list" (default) or "array"
```

Precedence: declaration `render_as` -> `[constants] collection_rendering` -> `"value_list"`.
Unsupported adapters (such as SQL Server native arrays or BigQuery nested arrays) still fail
compilation; see [Collections and Rendering](constants/collections-and-rendering.md#project-default).

## Path defaults

Per-directory model defaults accepting any `MODEL()` field (keys match paths below `sql/models/`,
supporting `*` for one segment and `**` for any depth):

```toml
[path_defaults.staging]
materialized = "view"
tags = ["staging"]

[path_defaults.marts]
materialized = "table"
tags = ["marts"]
replay_on_change = "full"
```

### Which path default applies

Each model inherits **at most one** `[path_defaults]` entry—entries are not merged with each other:

1. Non-wildcard keys beat wildcard keys (deepest path wins).
2. Among wildcard keys, more literal segments win, then more `*`, then fewer `**` (ties fail
   compilation).

**Layering order:** `[defaults]` -> nearest matching `[path_defaults]` -> `MODEL()` header. Most
keys replace; `tags` and `row_diff_exclude_columns` union, and `row_diff_tolerances` deep-merges.
Set `row_diff_sample_rows = 0` to disable an inherited sample.

## Settings

Global feature toggles under `[settings]`:

| Field | Default | Description |
| --- | --- | --- |
| `sql_analysis` | `true` | Compile-time SQL syntax, column binding, type, and output analysis |
| `require_sql_analysis` | `false` | Project file only; allows `sql_analysis false` only on unparseable SQL and forbids disabling in `sqlbuild_local.toml` ([SQL analysis](models/configuration.md#sql-analysis)) |
| `query_change_tracking` | `true` | Rebuild models when compiled SQL changes (ignoring whitespace/comments/keyword case) |
| `check_declared_columns` | `true` | Verify declared columns and `nullable false` even without `contract` ([Contracts](models/contracts.md)) |
| `concurrency` | `1` | Default worker connections ([Target concurrency](#target-concurrency)) |
| `microbatch_concurrency` | `false` | Permit `batch_concurrency > 1` on microbatch models |
| `auto_load_sources` | `true` | Automatically run managed loaders during `sqb build` |
| `table_promotion_mode` | `"staged"` | `"staged"` (build staging, audit, then swap) or `"immediate"` |
| `default_audit_severity` | `"error"` | `"warn"` or `"error"` |
| `default_audit_run_scope` | `"delta_and_final"` | `"final"` or `"delta_and_final"` |
| `unit_test_max_real_models` | `10` | Max unmocked models per SQL unit test |
| `test_timeout`, `scenario_timeout`, `cancel_grace` | `"30s"`, none, `"5s"` | Per-unit-test and per-scenario timeouts or `"disabled"`; how long a cancelled Python node's cancel callbacks may run ([Stopping on cancel](python-nodes/overview.md#stopping-on-cancel)) |
| `test_run_on`, `scenario_run_on` | `"auto"` | `"auto"` (local DuckDB via SQLBabel when supported), `"local"`, or `"warehouse"` |
| `delta_compile` | `true` | Incrementally recompile edited model/test SQL ([Compiling after an edit](../cli/compile.md#compiling-after-an-edit)) |
| `allow_missing_secrets` | `false` | `sqlbuild_local.toml` only; skip missing-secret errors in static commands |
| `allow_warehouse_round_trips` | `false` | Project file only; allow loaders and loads depending on SQL-reading assets ([Warehouse round trips](python-nodes/overview.md#warehouse-round-trips)) |
| `auto_widen` | `false` | Project file only; let loads, loaders and sinks widen a column SQLLoad infers instead of failing; an entry's own `auto_widen` wins ([When a column's type changes](models/sinks.md#when-a-columns-type-changes)) |
| `on_sub_millisecond` | `"fail"` | Project file only; `"truncate"` cuts digits finer than a millisecond from timestamps that loads, loaders and sinks write into an existing ClickHouse `DateTime64(3)` column; an entry's own setting wins ([ClickHouse tables another tool made](models/sinks.md#clickhouse-tables-another-tool-made)) |
| `ignore_audit_failures` | `false` | Continue past failing audits (recorded as `fail`) |
| `run_tests` | `true` | Run SQL unit tests in builds ([Skipping SQL unit tests](../cli/build.md#skipping-sql-unit-tests)) |
| `build_functions` | `true` | Create functions in builds ([Building without functions](../cli/build.md#building-without-functions)) |
| `record_run_host` | `true` | Store hostname in `_sqlbuild_runs` ([Run records](../cli/build.md#run-records)) |
| `warehouse_comments` | `true` | Project file only; write model, seed and snapshot descriptions to the warehouse as table and column comments. `false` writes none, for teams whose catalog tool owns comments ([Descriptions](models/configuration.md#descriptions)) |
| `require_descriptions` | `true` | Project file only; every named resource must have a description (`P010`). `false` lets undescribed resources compile, for projects being migrated ([Descriptions](models/configuration.md#descriptions)) |

### Unit test and scenario limits

- `unit_test_max_real_models` caps unmocked models in one unit test ([Real-model limit](testing-reference.md#real-model-limit)).
- `test_timeout` ([Time limits](testing-reference.md#time-limits)) and `scenario_timeout`
  accept positive durations (`"45s"`, `"10m"`) or `"disabled"`. Scenario timeout precedence:
  `--scenario-timeout` -> `SCENARIO(timeout "...")` -> target `execution_limits.scenario_timeout`
  -> `[settings] scenario_timeout`. Timed-out items cancel active statements and report `TIMEOUT`.

## Rules

```toml
[rules]
select = ["SQLCLEAN", "SQBRGRAPH", "XSQBRARCH"]
ignore = ["SQLCLEAN001"]
```

Configure built-in (`SQLCLEAN*`, `SQBR*`) and custom (`XSQBR*`) Rules in `sqlbuild_project.toml`
only. Use `[[rules.rule_exceptions]]` (`rule`, `path`, `reason`, plus `relation`/optional `cte` for
relation-level rules) and `[[rules.rule_ignores]]` (`paths`/`selectors`, `reason`). Inline
`-- sqb: ignore` is rejected (`SQBRSUPPRESSION000`); see [Compiler-integrated Rules](rules.md).

## Scopes

```toml
[scopes]
enforce_placement = false   # default true; downgrades placement errors to warnings during migration
```

Visibility errors remain errors. See [Where to Put Declarations](declaration-scopes/placement.md).

## References

```toml
[references]
enforce_explicit = false   # default true
```

By default, macros emitting raw `__ref()`/`__source()`/`__seed()` fail with `P006`, and hard-coded
project relation names in Python SQL fail (`P008` at compile time, warning at runtime). Set
`enforce_explicit = false` project-wide while migrating; see [Hard-coded relation names](python-nodes/sql-references.md#hard-coded-relation-names).

## Project variables

```toml
[vars]
schema_prefix = "analytics"
lookback_days = { default = 7, allowed = [7, 14, 30] }

[targets.prod.vars]
schema_prefix = "prod_analytics"
```

Use `@@name` in SQL. Target variables override project variables. Both a plain project value and a
table's `default` fix the variable's type. See [Declaring a variable](interpolation.md#declaring-a-variable).

## Janitor

```toml
[janitor]
enabled = false
retention_days = 14
archive_retention_days = 14
delete_tracked_only = true
exclude_patterns = ["audit_*", "tmp_*"]
in_use_window = "7d"
keep_in_use = false
```

| Field | Default | Description |
| --- | --- | --- |
| `enabled` | `false` | Enable [`sqb janitor`](../cli/janitor.md) |
| `retention_days` | `14` | Days stale before archiving |
| `archive_retention_days` | `14` | Days archived before deleting (`0` deletes immediately) |
| `delete_tracked_only` | `true` | Clean only fingerprint-tracked relations |
| `exclude_patterns` | `[]` | Glob patterns skipped by janitor |
| `direct_state_history_versions` | `20` | History rows retained per identity in SQLBuild state tables |
| `in_use_window` | `"7d"` | Lookback window for recent query reads ([Relations in use](../cli/janitor.md#relations-in-use)) |
| `keep_in_use` | `false` | Skip archiving relations read within `in_use_window` (fails `C503` if usage cannot be read) |
| `prune_loader_schema` | `false` | Prune loaders' fingerprint history in the target's own `loader_schema`, through `loader_connection` when set ([Loader schema](../cli/janitor.md#loader-schema)) |

## Migrations

```toml
[migrations]
old_name_views = "30d"   # duration before janitor drops compatibility views, or false
```

Overridable per model with `old_name_view`; see [Old names](models/migrations.md#old-names).

## Dynamic

```toml
[dynamic]
heartbeat_grace = "30m"      # silence grace (> 1m) before another build resumes/takes over paused dynamic models
allow_ignore_grace = false   # allow `sqb build --ignore-dynamic-grace` (otherwise fails A719)
```

See [Dynamic models](models/dynamic.md).

## Scenario

```toml
[scenario]
run_namespace = "orders-job-123"   # optional 1–128 chars [A-Za-z0-9._-]
```

Precedence: `--scenario-namespace` -> `SQLBUILD_SCENARIO_NAMESPACE` -> local config -> project
config. See [Local scenario testing](scenarios.md#local-scenario-testing).

## Testing

```toml
[testing.local]
allow = { hash = true }   # Snowflake projects only; allow/refuse named SQLBabel differences
```

See [Allowing known differences and overrides](testing-reference.md#allowing-known-differences-and-overrides).

## Git

```toml
[git]
base_ref = "origin/main"   # Git ref used by `--since @base` and `sqb review`
since_include = ["config"] # Repository paths `--since` extracts with the base revision
```

## Review

Defaults for [`sqb review`](../cli/review.md):

```toml
[review]
against = "prod"
downstream = "critical"        # critical | all | none
schema_prefix = "review"
critical_tags = ["critical"]
```

`against` (or `--against`) is required.

## Changes

Project defaults for `sqb build --changed` and `sqb plan --changed`:

```toml
[changes]
counts = ["definition"]   # "definition", "source_data", or both
reach = "job"             # "job" (stop at other triggered jobs) or "all"
```

See [Building only what changed](../cli/build.md#building-only-what-changed).

## Job concurrency limits

```toml
[job_concurrency_limits]
supplier_api = 2               # 1..10000 slots

[targets.dev.job_concurrency_limits]
supplier_api = 1
```

Jobs and job groups take them with `job_concurrency_limits = { supplier_api = 1 }`. See [Job concurrency limits](concurrency.md#jobs-sharing-something-else-job-concurrency-limits).

## dbt

Configure `[dbt]` for side-by-side dbt projects; see
[Using SQLBuild with dbt](dbt-compatibility/overview.md#configuration).

## Skills

```toml
[skills]
targets = ["agents", "claude"]   # agent targets to install ("opencode" for explicit override)
auto_update = false              # refresh stale SQLBuild-owned generated skill files automatically
```

See [`sqb skills`](../cli/skills.md).

## Project layout

Warehouse code lives under `sql/` and imported Python under `python/`:

```text
<project>/
├── sql/                  models/, seeds/, sources/, schemas/, macros/, functions/, enums/, constants/, audits/, hooks/
├── python/               nodes/, providers/, event_sinks/, materializations/, adapters/ (or adapter.py)
├── orchestration/        jobs, job groups, sensors, calendars
├── rules/                custom project rules
├── tests/                unit/, scenarios/, overrides/, python/, orchestration/
├── roles.toml            optional project roles
├── sqlbuild_project.toml
└── sqlbuild_local.toml   gitignored
```

- Unknown top-level entries or unknown entries directly inside `sql/` or `python/` fail compilation
  with `D018` unless listed in `extra_paths = ["docs/", "sql/notes/"]` or ignored by `.gitignore`.
  Standard files (`README.md`, dotfiles, `target/`, `logs/`, local `.duckdb`/`.sqlite*` files,
  Python lockfiles/manifests, `env_file` files, `config_dir` and `sqb dev` state) are allowed.
- Python modules are allowed only under `python/`, `rules/`, `orchestration/`, `sql/hooks/python/`,
  `sql/functions/python/`, `sql/macros/`, `sql/enums/`, `sql/constants/`, and scoped `_macros/`,
  `_enums/`, `_constants/` folders (`D016` elsewhere). See
  [The `python/nodes/` folder](python-nodes/overview.md#the-pythonnodes-folder).
- External orchestrator code (Dagster, Rivers) lives outside the SQLBuild project directory.

## sqlbuild_local.toml

Optional gitignored local overrides. Explicitly set fields merge over `sqlbuild_project.toml` by
connection or target name:

```toml
target = "dev"

[targets.dev]
schema = "dev_alice"
loader_schema = "raw_alice"

[connections.local]
database = "my_local.duckdb"

[settings]
sql_analysis = false
concurrency = 4

[vars]
debug_mode = "true"
```

Supports `target`, `adapter`, `[connections.<name>]`, `[targets.<name>]`, `[settings]` and `[vars]`.
