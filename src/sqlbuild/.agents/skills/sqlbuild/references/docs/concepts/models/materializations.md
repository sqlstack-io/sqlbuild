<!-- generated-by: sqlbuild skills -->

# Materializations

> Choose how SQLBuild persists model output.

Online: https://sqlbuild.com/docs/concepts/models/materializations/

## Contents

- View
- Table
- Incremental
- Snapshot
- Dynamic
- Custom
- Access on rebuilt tables
- When a build fails

The `materialized` field selects how a model becomes a warehouse relation.

## View

Creates or replaces a database view on each build:

```sql
MODEL (description "One row per order", materialized view);

SELECT id AS order_id, customer_id, status
FROM __source("raw__orders")
```

SQLBuild doesn't add runtime casts to a view. With `contract enforced`, the created view's column names are checked against the contract, and its types at compile time; see [Contracts](contracts.md#runtime).

## Table

Builds the new table in a staging table, checks its types and contract, runs blocking audits, and only then replaces the old table.

```sql
MODEL (description "One row per order", materialized table);

SELECT customer_id, COUNT(*) AS total_orders
FROM __ref("stg_orders")
GROUP BY customer_id
```

Set `[settings] table_promotion_mode = "immediate"` to build straight into the destination and audit afterwards. A build that replaces the existing table of an incremental model that isn't microbatch, such as `--full-refresh` or a full `replay_on_change` rebuild, still builds a staging table and checks and audits it first, so a refused build leaves the live table, its rows and its grants in place. Immediate promotion can't enforce declared types or `contract enforced`. A model with `contract enforced` is a `K011` compile error; a model with declared types fails when it builds.

## Incremental

On a normal incremental run, applies append, delete/insert, or merge DML from a staged delta. Delete/insert removes matching keys or cursor ranges before inserting replacement rows. Cursor configuration controls replay bounds, may split work into microbatches, and can leave a rolling window's period in progress for a later run.

```sql
MODEL (
  description "Example model",
  materialized incremental,
  incremental_strategy delete_insert,
  cursor activity_hour,
  cursor_type timestamp,
  cursor_grain hour,
  unique_key [activity_hour],
);
```

The first run, `--full-refresh` and a full `replay_on_change` rebuild build the whole table, as a table model does. A microbatch model instead drops the table and rebuilds it batch by batch.

See [Incremental](../incremental.md) for cursor semantics, replay, schema changes, and microbatch execution.

## Snapshot

Maintains historical row versions with SCD Type 2 semantics:

```sql
MODEL (
  description "One row per customer",
  materialized snapshot,
  unique_key [customer_id],
  snapshot_strategy timestamp,
  updated_at updated_at,
);

SELECT customer_id, name, plan, status, updated_at
FROM __source("customers")
```

See [Snapshots](../snapshots.md) for timestamp and check strategies, historical inputs, and full-refresh policies.

## Dynamic

The warehouse keeps the model up to date on a schedule you set, and builds pause it while they change its inputs:

```sql
MODEL (description "One row per customer per order date", materialized dynamic, refresh (lag 1h));

SELECT customer_id, CAST(ordered_at AS DATE) AS order_date, SUM(amount) AS revenue
FROM __ref("stg_orders")
GROUP BY customer_id, CAST(ordered_at AS DATE)
```

See [Dynamic models](dynamic.md) for its settings, what the plan shows and what happens when a build dies.

## Custom

A project-local Python materialization can manage specialized persistence with adapter access, schema findings, query-change state, declared columns, and `ctx.run_audits`.

```sql
MODEL (
  description "One row per order",
  materialized partition_tracked,
  placeholders (
    partition_start "'2026-04-01'",
    partition_end "'2026-04-05'",
  ),
  config (
    tracking_table partition_state,
    partition_column order_date,
  ),
);

SELECT *
FROM __ref("stg_orders")
WHERE ordered_at >= @@@partition_start
  AND ordered_at < @@@partition_end
```

The `config` block is passed to the Python function through `ctx.config`. Runtime-owned `@@@placeholder` values remain unresolved until materialization execution.

The custom function owns staging, runtime type or contract enforcement, audit timing, promotion, and rollback. Copy rows between relations with an explicit column list, such as `INSERT INTO target (a, b) SELECT a, b FROM staging`, because a relation's column order can differ from the model's `SELECT`. Framework final audits run after the function returns unless `MaterializationResult.audit_results` is populated. A custom materialization can call `ctx.run_audits` against a staging relation before applying changes and return those results through `MaterializationResult.audit_results`.

## Access on rebuilt tables

When a build, a full refresh or a [model migration](migrations.md#decisions)
replaces a table, the new table goes live with the access granted on the old one, so readers you
granted keep working without a post-hook.

| Warehouse | What the rebuilt table keeps |
|-----------|------------------------------|
| Snowflake | Every privilege `SHOW GRANTS` lists, with `WITH GRANT OPTION`, and the owning role |
| PostgreSQL | Table and column privileges, including `PUBLIC` and `WITH GRANT OPTION`, and the owner |
| SQL Server | Object and column permissions, including `DENY` and `WITH GRANT OPTION`, and an explicit owner |
| Databricks | Unity Catalog privileges granted on the table itself, and an owner other than the build's principal |
| ClickHouse | Grants stay on the table name |
| BigQuery | Roles bound in the table's own IAM policy |

Details:

- A column grant is kept only when the rebuilt table still has that column.
- When the build's role can't read or give back a grant, the build fails with `R007`. Give the
  build's role the right to manage grants on the table, or run the build as the role that owns it.
- With staged promotion, that failure leaves the live table in place. With immediate promotion, a
  table model is already rebuilt and may lack some of its grants; a rebuild of an incremental model
  that isn't microbatch is staged, so its live table stays in place.
- On Snowflake, a grant to a share can't be given back to a rebuilt table, so the build fails with
  `R007` before it replaces the table.
- On BigQuery, `GRANT` can't give back a conditional binding, or a binding to a member it can't
  name (such as a `principalSet://` identity). A staged rebuild or a migration that would drop one
  fails before it replaces the table.

## When a build fails

| Materialization | What a failed build leaves |
|-----------------|----------------------------|
| View | The new view. Audits run after it is replaced. |
| Table (staged, the default) | The old table, untouched. Checks and audits run before it is replaced. |
| Table (`immediate`) | The new table. Audits run after it is replaced. |
| Incremental | The old table if a delta audit fails, or if a full rebuild is refused or fails an audit. Rows already written stay if a final audit or a later microbatch fails. |
| Microbatch full rebuild | A partly rebuilt table; the old one was dropped first. |
| Dynamic | The created or altered dynamic table, resumed. Audits run after it changes. |
| Custom | Whatever the custom materialization does. |
