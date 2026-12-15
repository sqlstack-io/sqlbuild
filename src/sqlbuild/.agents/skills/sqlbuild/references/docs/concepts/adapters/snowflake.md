<!-- generated-by: sqlbuild skills -->

# Snowflake

> Snowflake adapter configuration for SQLBuild.

Online: https://sqlbuild.com/docs/concepts/adapters/snowflake/

## Contents

- Connection config
- Command-group warehouses
- Case-sensitive column names
- Metadata reads
- State tables
- Dynamic models
- Cost estimates
- Functions in unit tests

Snowflake requires the optional `snowflake-connector-python` extra:

```bash
pip install 'sqlbuild[snowflake]'
# or
uv pip install 'sqlbuild[snowflake]'
```

## Connection config

```toml
adapter = "snowflake"
default_target = "dev"

[connections.warehouse]
account = "my_org-my_account"
user = "my_user"
password = "my_password"
role = "TRANSFORM_ROLE"
warehouse = "TRANSFORM_WH"

[targets.dev]
connection = "warehouse"
database = "ANALYTICS"
schema = "RAW"
```

Connection fields pass directly to `snowflake.connector.connect()` (including key-pair auth, OAuth,
and SSO; see the
[Snowflake Connector docs](https://docs.snowflake.com/en/developer-guide/python-connector/python-connector-connect)).
Set authoritative `database` and `schema` on targets so one connection can be shared across
targets (`prod`, `dev`, etc.).

On connect, SQLBuild applies the connection's role and warehouse, then the active target's
database and schema. SQLBuild defaults `SNOWFLAKE_DISABLE_PLATFORM_DETECTION=true` when unset to
avoid cloud metadata probes and expired AWS SSO warnings; set it to `false` in the environment to
re-enable detection.

SQLBuild sets `client_session_keep_alive = true` unless the connection or its
`session_parameters` set it, so the connector keeps the login alive through long statements and
idle waits. Set it to `false` to let an idle login expire after Snowflake's session timeout.

A long run can still outlive its Snowflake login. When a statement fails with `390114` because the
login expired, SQLBuild logs in again with the same connection settings, returns the session to its
role, warehouse, database and schema, runs the statement once more and records a warning.

- SQLBuild retries only a statement Snowflake never received, so no statement runs twice.
- A statement inside a transaction, a `COMMIT` or `ROLLBACK`, and any statement after the session
  ran `ALTER SESSION`, `SET` or created a temporary object fail with `390114`, because a new login
  would lose that state.
- Each statement retries once. A second expiry fails it.
- `externalbrowser`, `username_password_mfa` and `oauth_authorization_code` logins need a person to
  sign in again, so their statements fail with `390114`.

### Loader and transformer roles

When raw tables belong to a loading role and models to a transforming one, give the target both
connections. Loads then write as `LOADER_ROLE` and models build as `TRANSFORM_ROLE`
([Loader and transformer roles](../python-nodes/loaders.md#loader-and-transformer-roles)).
Before the run, a load `LOADER_ROLE` definitely can't write is refused with `N011`
([Checked before the run](../python-nodes/loaders.md#checked-before-the-run)):

```toml
[connections.loader]
account = "my_org-my_account"
user = "${ENV:SNOWFLAKE_LOADER_USER}"
role = "LOADER_ROLE"
warehouse = "LOAD_WH"

[targets.prod]
connection = "warehouse"
loader_connection = "loader"
database = "ANALYTICS"
schema = "PROD"
```

## Command-group warehouses

Name each target's Snowflake warehouses, then choose one name for build, ad-hoc query, and
location-sync commands. Jobs, models, and `--warehouse` pick a warehouse by the same names:

```toml
[connections.warehouse]
account = "my_org-my_account"
warehouse = "ANALYTICS_WH"   # fallback for all commands

[targets.prod]
connection = "warehouse"
database = "ANALYTICS"
schema = "PROD"
build_warehouse = "transform"
query_warehouse = "adhoc"
sync_warehouse = "small"

[targets.prod.warehouses]
transform = "TRANSFORM_WH"
adhoc = "ADHOC_WH"
small = "TINY_WH"
large = "LARGE_WH"
```

| Target key | Commands |
| --- | --- |
| `build_warehouse` | `audit`, `build`, `check`, `clone`, `dbt` (SQLBuild work), `load`, `plan`, `seed` |
| `query_warehouse` | `contract`, `cost`, `debug`, `diff`, `freshness`, `janitor`, `query`, `scenario`, `test` |
| `sync_warehouse` | `location` warehouse metadata syncs (falls back to `query_warehouse`, then the connection `warehouse`, then `build_warehouse`) |

Precedence (highest first): `--warehouse <name>` -> model `warehouse` -> job `warehouse` -> target
`build_warehouse`, `query_warehouse`, or `sync_warehouse` -> connection `warehouse` -> Snowflake
user default. Model and job warehouses apply to builds only. Run `sqb debug` to verify effective
warehouses.

- **Names:** each key under `[targets.<target>.warehouses]` is a name, and its value is the
  warehouse. Values support `${ENV:...}` and `${var}` templates and must be valid Snowflake
  identifiers (unquoted or double-quoted). A command that uses a name whose variable is unset
  fails, naming the name and the variable; it never falls back to another warehouse.
- **Choosing a name:** `build_warehouse`, `query_warehouse`, `sync_warehouse`, `--warehouse`, a
  job's `warehouse`, and a model's `warehouse` each name a warehouse of the target. A name the
  target doesn't define fails with `C261`, listing the names it does define. A name called
  `build`, `query`, or `sync` is used only when its key names it: defining `build` without
  setting `build_warehouse` fails with `C261`, so set `build_warehouse = "build"` to use it.
- **Local overrides:** `sqlbuild_local.toml` can set the same keys for a target. Its names and
  choices override the project's.

### A job's own warehouse

Set `[settings] warehouse = "large"` in a job TOML file to run that job's nodes (including its
audits, covered SQL tests, microbatches, loads, and Python nodes) on the warehouse `large` means in
the build target. When all selected jobs share one warehouse—or on a server job run—the entire
build runs on that warehouse. When a build mixes jobs with different warehouses, each job's nodes
run on its own warehouse while other nodes and bookkeeping use the `build_warehouse`.

Compile checks the name against every target the job may run in: its `targets`, or every target
when it lists none. A target that doesn't define the name fails at the setting:

```text
error[C261]: orchestration/jobs/nightly_orders.toml:6:13: job nightly_orders names warehouse 'ordrs', which target prod does not define
```

`--warehouse` overrides all job warehouses for that invocation. Two named jobs giving the same
node different warehouses fail with `S027`
([Settings when a build names a job](../orchestration/jobs.md#settings-when-a-build-names-a-job)).

### A model's own warehouse

Set `warehouse` in a SQL model's header to run that model's node on the warehouse the name means in
the build target:

```sql
MODEL (description 'Orders.', materialized table, warehouse 'large');
```

The model's warehouse wins over the warehouse of the job that selects it, and `--warehouse`
overrides both. Compile checks the name against every target. A target that doesn't define it
fails, including a target that defines no names:

```text
error[C261]: model 'orders' names warehouse 'larg', which target prod does not define
```

Setting a model's `warehouse` doesn't plan a rebuild of the model.

### Warehouse names on other adapters

| Adapter | Target `warehouses` and `*_warehouse` keys | Job and model `warehouse` | `--warehouse` |
| --- | --- | --- | --- |
| Snowflake, and adapters extending it | Applied | Applied; `C261` when a target defines no names | Applied |
| DuckDB and other adapters without session warehouses | Rejected | Not applied; plans and `sqb debug` say why | Fails with `C260` |

On an adapter without session warehouses, a plan shows each name it doesn't apply:

```text
Warehouse large of job nightly_orders is not applied: duckdb has no warehouse
```

- A Snowflake project that switches to DuckDB in `sqlbuild_local.toml` keeps its target warehouse
  keys. They are not applied.
- Job and model names are still checked against the targets that define names.

## Case-sensitive column names

Snowflake folds unquoted column names to uppercase. When referencing a quoted mixed- or lower-case
column in model settings (`unique_key`, `updated_at`, `observed_at`, `check_columns`, `cursor`,
`merge_exclude_columns`), include the double quotes inside the string:

```sql
MODEL (
  description 'Order history.',
  materialized snapshot,
  unique_key ['"orderId"'],
  snapshot_strategy timestamp,
  updated_at '"updatedAt"',
);
```

## Metadata reads

Planning and builds read table, view, and column metadata via `SHOW` commands, which do not resume
a suspended warehouse. Source freshness (`INFORMATION_SCHEMA`), schemas with 10,000+ columns, and
fallback source probes may require a running warehouse. Run `sqb plan -v` to inspect metadata
queries.

## State tables

SQLBuild creates its `_sqlbuild_*` state tables as permanent tables with 90 days of time travel (1
day on editions limited to 1) and never alters existing state tables. Model table types follow each
model's `table_type` setting.

## Dynamic models

[Dynamic models](../models/dynamic.md) map to Snowflake dynamic tables
(`materialized dynamic`; `materialized materialized_view` fails with `A014`).

| Required grant | Purpose |
| --- | --- |
| `CREATE DYNAMIC TABLE` on target schema | Create and recreate dynamic models |
| Ownership or `OPERATE` on dynamic table | Suspend, resume, refresh, and alter |
| `USAGE` on `refresh_warehouse` | Run scheduled refreshes |

Upstream tables must have change tracking enabled: SQLBuild enables it automatically on upstream
table/snapshot models; for external source tables not owned by the build role, run
`ALTER TABLE <source> SET CHANGE_TRACKING = TRUE`.

## Cost estimates

Snowflake builds compute an attributed query-cost estimate from `INFORMATION_SCHEMA.QUERY_HISTORY`
for visible queries, converted from credits using the first available price:

1. `[cost] usd_per_credit` in `sqlbuild_project.toml`
2. `SNOWFLAKE.ORGANIZATION_USAGE.RATE_SHEET_DAILY` (if readable by the role)
3. Snowflake's public on-demand Enterprise list price for the account's region (shown as `"est."`)

A rate-sheet price is kept for the UTC day and a list price for an hour, separately for each account
and role. The first cost collection after that hour reads the rate sheet again, so a role granted it
later gets its price from then on. Setting `[cost] usd_per_credit` skips the lookup and the kept
prices.

Cost records are stored in `_sqlbuild_resource_costs` in the target's schema (or `default_schema`
when `schema = "preserve"`; missing `default_schema` fails with `S105`). Inspect them with
`sqb cost`, `sqb cost latest`, `sqb cost <run_id>`, or `sqb cost history --since 7d` (all support
`--json` and `--json-output`). Under [`sqb server`](../../cli/server.md), estimated query costs appear
on the Run, Model, Cost (7/30-day breakdown by job, folder, and model), and Overview pages.

If query history is not yet available after a build, cost is recorded as `pending` (never `$0`) and
collected later by `sqb cost <run_id>` or subsequent builds without resuming a suspended warehouse.

Cost estimates cover attributed query compute visible to the role only—they exclude warehouse
resume/idle time, the 60-second minimum, cloud-services credits, contract discounts, and
multi-cluster billing.

## Functions in unit tests

`sqb test` creates each referenced SQL or Python function as a `TEMPORARY FUNCTION` in the
session's current database and schema (or the function's own schema when unset), so fresh dev
environments need no prior build. Missing `CREATE FUNCTION` privilege fails with `T006`
([Functions in `sqb test`](../testing-reference.md#functions-in-sqb-test)).
