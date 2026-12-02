<!-- generated-by: sqlbuild skills -->

# Snowflake

> Snowflake adapter configuration for SQLBuild.

Online: https://sqlbuild.com/docs/concepts/adapters/snowflake/

## Contents

- Connection config
- Session initialization
- Command-group warehouses
- Case-sensitive column names
- Metadata reads
- State tables
- Dynamic models
- Shared connections across targets
- Cost estimates
- Functions in unit tests

Snowflake requires the optional `snowflake-connector-python` dependency:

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

Connection fields are passed directly to `snowflake.connector.connect()`. See the [Snowflake Connector documentation](https://docs.snowflake.com/en/developer-guide/python-connector/python-connector-connect) for all available options, including key-pair authentication, OAuth, and SSO. Put the authoritative database and schema on the target.

SQLBuild turns off the connector's platform detection by setting
`SNOWFLAKE_DISABLE_PLATFORM_DETECTION=true` when the variable is unset. Detection runs on every
connect: it probes cloud metadata endpoints, calls AWS to identify the caller for client
telemetry, and can print `botocore` warnings when an AWS SSO session has expired. To keep it on,
set the variable yourself before running `sqb`, for example `SNOWFLAKE_DISABLE_PLATFORM_DETECTION=false`.

## Session initialization

On connect, SQLBuild applies the connection's role and warehouse, then applies the active
target's authoritative database and schema. These ensure the session context is set correctly
regardless of the user's default settings.

## Command-group warehouses

Builds and ad-hoc queries usually need different compute. A target can set a warehouse for each
group of commands, so `sqb build` runs on a large warehouse while `sqb query` and `sqb diff` use a
small one:

```toml
[connections.warehouse]
account = "my_org-my_account"
warehouse = "ANALYTICS_WH"            # fallback for every command

[targets.dev]
connection = "warehouse"
database = "ANALYTICS"
schema = "DEV"

[targets.dev.warehouses]
build = "BUILD_WH"
query = "ADHOC_WH"
```

| Group | Commands |
|-------|----------|
| `build` | `audit`, `build`, `check`, `clone`, `dbt` (SQLBuild's own work), `load`, `plan`, `seed` |
| `query` | `contract`, `cost`, `debug`, `diff`, `freshness`, `janitor`, `query`, `scenario`, `test` |
| `sync` | `location`: a code location's warehouse syncs, which read metadata and SQLBuild's small state tables |

Each command uses the first of these that is set:

1. `--warehouse <name>`, for that run only
2. For `sqb build`, the `warehouse` of a named job, for that job's nodes only; see below
3. The target's warehouse for the command's group
4. The connection's `warehouse`
5. The Snowflake user's default warehouse

A location's syncs use the target's `sync` warehouse, else its `query` warehouse, else the
connection's `warehouse`, so a sync never wakes the target's `build` warehouse just to read
metadata. Only when the connection sets no `warehouse` does a sync use the `build` warehouse. Set
`sync` when the syncs need their own warehouse:

```toml
[targets.dev.warehouses]
build = "BUILD_WH"
query = "ADHOC_WH"
sync = "TINY_WH"
```

Runs that a location executes, such as `sqb build`, use their own command's group.

Every connection a command opens starts on the same warehouse. Tests and audits that run inside
`sqb build` use the `build` warehouse. Under `sqb dbt`, dbt's own nodes use the warehouse in their
dbt profile.

### A job's own warehouse

A job can run its nodes on a warehouse of its own:

```toml
# orchestration/jobs/nightly_orders_job.toml
[settings]
warehouse = "ORDERS_WH"
```

A server run of the job, and a build whose named jobs all set the same warehouse, such as
`sqb build --select job:nightly_orders_job`, runs entirely on `ORDERS_WH`, as if passed
`--warehouse ORDERS_WH`: setup, planning and bookkeeping included. Nodes the build selects outside
the named jobs, such as upstream models in `--select +job:nightly_orders_job`, run there too.

When the named jobs set different warehouses, or only some set one, each job's nodes run on its
own warehouse. Its models' audits, its SQL tests, microbatch batches, source loads and Python nodes
go with them, and loaders and Python code that open their own connections from the context's
`connection_config` get the job's warehouse there too. A SQL test runs on a job warehouse only
when every node it covers runs there. Everything else in the build, including nodes selected
without naming a job and the build's own bookkeeping, stays on the `build` warehouse.

The connection running a node switches with `USE WAREHOUSE` only when the node needs a different
warehouse than the connection is on, and switches back before it runs a node outside the job.
Connections return to the `build` warehouse when the build ends. Without a configured warehouse,
SQLBuild reads the session's warehouse once before the first switch, so it can switch back.

`--warehouse` puts the whole build on one warehouse and leaves the jobs' warehouses out. Two named
jobs that give one node different warehouses fail with `S027`; see
[Settings when a build names a job](../orchestration/jobs.md#settings-when-a-build-names-a-job).
A job's warehouse must be a Snowflake identifier like a group warehouse (`C261`), and it needs the
Snowflake adapter or one built on it (`C260`). Cost estimates read each query's warehouse, so a
build's cost names every warehouse it used.

A group warehouse wins over a connection `warehouse` from either file. To change one for yourself,
set the group in `sqlbuild_local.toml`; the other group keeps its project value:

```toml
# sqlbuild_local.toml
[targets.dev.warehouses]
query = "ALICE_XS_WH"
```

Values accept `${ENV:...}` and `${my_var}` templates and must be Snowflake identifiers, unquoted
(`ADHOC_WH`) or double-quoted (`"Adhoc WH"`). `sqb debug` shows each group's warehouse and where it
came from.

Groups need the Snowflake adapter or a custom adapter built on it; on other adapters they are an
error. If you switch `adapter` locally, for example to DuckDB, the shared groups are ignored and
`sqb debug` reports them as `not used`.

## Case-sensitive column names

Snowflake stores an unquoted column name in upper case, so `order_id` and `ORDER_ID` name the
same column. A column created with a quoted name in mixed or lower case, such as `"orderId"`,
keeps its exact case, and only the quoted name reads it.

Model settings that name such a column (`unique_key`, `updated_at`, `observed_at`,
`check_columns`, `cursor` and `merge_exclude_columns`) take the quoted name inside a string:

```sql
MODEL (
  description 'Order history.',
  materialized snapshot,
  unique_key ['"orderId"'],
  snapshot_strategy timestamp,
  updated_at '"updatedAt"',
);
```

A snapshot or microbatch build stops when an unquoted setting names a case-sensitive column, with
an error such as
`unique_key 'orderId' names the case-sensitive column "orderId"; write it with its quotes, as '"orderId"'`.

## Metadata reads

Planning and builds read table, view and column metadata with `SHOW` commands, which don't need a
running warehouse. Source freshness, which reads `LAST_ALTERED` from `INFORMATION_SCHEMA`, and
columns of a schema with 10,000 or more columns need one. Probes for sources the listing didn't
find may need one too. Run `sqb plan -v` to see each metadata query with its time
and row count.

## State tables

SQLBuild records its state in `_sqlbuild_*` tables. On Snowflake it creates them as permanent tables
with 90 days of time travel, or 1 day on editions that allow only that. It never alters an existing
state table. Models are not affected: their table type follows the model's `table_type` setting.

## Dynamic models

A [dynamic model](../models/dynamic.md) is a Snowflake dynamic
table. `materialized materialized_view` fails with `A014`; use `materialized dynamic`.

The build role needs these grants:

| Grant | Why |
|-------|-----|
| `CREATE DYNAMIC TABLE` on the model's schema | Create and recreate the model |
| Ownership or `OPERATE` on the dynamic table | Suspend, resume, refresh and alter it during builds |
| `USAGE` on the `refresh_warehouse` | Run the scheduled refreshes |

Dynamic tables refresh from changes, which needs change tracking on every table they read:

- A table or snapshot model that a dynamic model reads, directly or through views, is built with
  change tracking on.
- For a source table, Snowflake turns change tracking on when the build role owns the table.
  Otherwise its owner runs `ALTER TABLE <source> SET CHANGE_TRACKING = TRUE`.

Builds record the models they pause in the `_sqlbuild_dynamic_pauses` state table, so another
build can tell whether they are still held.

## Shared connections across targets

Use multiple targets to reuse one Snowflake connection while selecting different authoritative
databases and schemas:

```toml
adapter = "snowflake"

[connections.warehouse]
account = "my_org-my_account"
user = "my_user"
password = "my_password"
role = "TRANSFORM_ROLE"
warehouse = "TRANSFORM_WH"

[targets.prod]
connection = "warehouse"
database = "PROD_DB"
schema = "prod"

[targets.dev]
connection = "warehouse"
database = "DEV_DB"
schema = "dev"
```

## Cost estimates

Snowflake builds show a compact per-run busy-compute estimate. SQLBuild attributes visible
overlapping query intervals fairly across active queries, converts attributed seconds using the
warehouse-size credit rate, and estimates USD from a price per credit. The price is the first of:

1. `usd_per_credit` under `[cost]`, your contract rate:

   ```toml
   [cost]
   usd_per_credit = 2.73
   ```

2. The account's rate sheet, `SNOWFLAKE.ORGANIZATION_USAGE.RATE_SHEET_DAILY`, when the connection's
   role can read it (an organisation role). Without that permission SQLBuild moves on quietly.
3. Snowflake's public on-demand list price for the account's region at Enterprise edition, from the
   Snowflake Service Consumption Table effective 2026-11-20. This is an estimate and shows as
   "est."; a region not in SQLBuild's table is priced as AWS US East.

The rate sheet or list price is looked up once per account per UTC day and kept in
`target/cost/credit_price.json`. Builds record costs in a `_sqlbuild_resource_costs` table in the
target's schema. A target with `schema = "preserve"`, or a schema each model resolves, keeps it in
its `loader_schema`; without one, Snowflake has no default schema for it, so any build with work
to run stops with `S105` before running anything (see
[SQLBuild's own tables](../project-configuration.md#sqlbuilds-own-tables-without-a-target-schema)).
Each row of `_sqlbuild_resource_costs` records the price it used
in `usd_per_credit` and where it came from in `usd_per_credit_source` (`config`, `rate_sheet` or
`list_price`). SQLBuild adds both columns to an existing table the first time it writes to it; rows
recorded before then leave them empty. Use `sqb cost`, `sqb cost latest`, `sqb cost <run_id>`, or
`sqb cost history --since 7d` to inspect persisted records. `--json` and `--json-output PATH`
provide a versioned, decimal-safe output contract. Pending detail records are refreshed from
Snowflake when inspected again.

Under [`sqb server`](../../cli/server.md), the UI labels the same figures "estimated query cost":

| Page | Shows |
| --- | --- |
| Run | The run's total, then each model and each warehouse, most expensive first |
| Model, Runs tab | The model's cost and query time in each build over the last 30 days |
| Cost | A selection's cost over 7 or 30 days, by job and folder down to each model, against the period before, with a trend per day |
| Overview | The last 7 days' total, linking to the Cost page |

Figures are in dollars, marked "est." when priced at the list price; their tooltips give the
credits, the price per credit and its source. A run whose cost isn't final shows "Cost pending" or
"Partial", never $0.

The Cost page takes a selection as `sqb build --select` does, and the server resolves it against
the current deploy. The same reads are in the control API: `readCostSelection` returns each job's
cost on each selected model for the period and the one before, with daily series by job and
top-level folder, and `readCostSeries` returns daily series for up to 200 groups by job, folder
and model.

The estimate is read from `INFORMATION_SCHEMA.QUERY_HISTORY` when the run finishes. If it can't be
read within 30 seconds, the build is unaffected and its cost is recorded as `pending`;
`sqb cost <run_id>` collects it later. Any other failure is recorded as `collection_failed` with the
Snowflake error. Each later build in the target also re-reads up to three pending, partial or failed
runs from the last six days while its warehouse is still running, so the server's figures complete
without resuming a suspended warehouse. A failed collection is tried at most three times in all.

The estimate is attributed compute, not your Snowflake bill. It sees only query history visible to
the executing role, and leaves out warehouse resume and idle time, the 60-second minimum,
cloud-services credits, contract adjustments and multi-cluster billing.

A statement run with your own `QUERY_TAG` may report missing warehouse metadata. Executed SQL is
kept under `target/run/`, which can hold sensitive data; the cost records under
`target/executions/` store only a digest of each statement.

## Functions in unit tests

`sqb test` creates each UDF and table function the selected tests call, SQL or Python, as a
`TEMPORARY FUNCTION __SQB_TEST__<NAME>` in the session's current database and schema, so a fresh
development environment needs no build first. A session without a current database or schema puts
the copy in the function's own database and schema, which must then exist. The role needs
permission to create functions there; otherwise `sqb test` stops with `T006`. See
[Functions in `sqb test`](../testing-reference.md#functions-in-sqb-test).
