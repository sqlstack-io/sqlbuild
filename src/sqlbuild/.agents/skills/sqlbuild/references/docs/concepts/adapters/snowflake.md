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

## Command-group warehouses

Assign separate Snowflake warehouses to build, ad-hoc query, and location-sync commands per target:

```toml
[connections.warehouse]
account = "my_org-my_account"
warehouse = "ANALYTICS_WH"   # fallback for all commands

[targets.dev]
connection = "warehouse"
database = "ANALYTICS"
schema = "DEV"

[targets.dev.warehouses]
build = "BUILD_WH"
query = "ADHOC_WH"
sync = "TINY_WH"
```

| Group | Commands |
| --- | --- |
| `build` | `audit`, `build`, `check`, `clone`, `dbt` (SQLBuild work), `load`, `plan`, `seed` |
| `query` | `contract`, `cost`, `debug`, `diff`, `freshness`, `janitor`, `query`, `scenario`, `test` |
| `sync` | `location` warehouse metadata syncs (falls back to `query`, then connection `warehouse`) |

Precedence (highest first): `--warehouse <name>` -> job `warehouse` (`sqb build` only) -> target
group warehouse -> connection `warehouse` -> Snowflake user default. Override any group locally in
`sqlbuild_local.toml`; values support `${ENV:...}` and `${var}` templates and must be valid
Snowflake identifiers (unquoted or double-quoted). Run `sqb debug` to verify effective warehouses.

### A job's own warehouse

Set `[settings] warehouse = "ORDERS_WH"` in a job TOML file to run that job's nodes (including its
audits, covered SQL tests, microbatches, loads, and Python nodes) on its own warehouse. When all
selected jobs share one warehouse—or on a server job run—the entire build runs on that warehouse.
When a build mixes jobs with different warehouses, each job's nodes run on its own warehouse while
other nodes and bookkeeping use the `build` warehouse.

`--warehouse` overrides all job warehouses for that invocation. Two named jobs giving the same
node different warehouses fail with `S027`
([Settings when a build names a job](../orchestration/jobs.md#settings-when-a-build-names-a-job)).
Requires the Snowflake adapter (`C260`) and a valid identifier (`C261`).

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

Cost records are stored in `_sqlbuild_resource_costs` in the target's schema (or `loader_schema`
when `schema = "preserve"`; missing `loader_schema` fails with `S105`). Inspect them with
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
