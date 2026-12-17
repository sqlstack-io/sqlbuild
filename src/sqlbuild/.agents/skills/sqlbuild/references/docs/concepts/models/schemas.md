<!-- generated-by: sqlbuild skills -->

# Reusable column schemas

> Declare a model's columns in its header, or once in a SCHEMA() that many models share.

Online: https://sqlbuild.com/docs/concepts/models/schemas/

## Contents

- Inline columns
- Declaring nullability
- Reusable schemas
- Model-local columns
- Model-specific column audits
- Inheritance
- Contracts and rebuilds
- Limitations

A model's columns, with their types, nullability, descriptions and audits, are declared in its
`MODEL()` header. When several models output the same columns, declare them once in a `SCHEMA()` and
bind each model to it.

## Inline columns

Use inline columns for metadata owned by one model:

```sql
MODEL (
  materialized view,
  description "Cleaned order records",
  columns (
    order_id (type INTEGER, nullable false, audits [not_null, unique]),
    customer_id (type INTEGER, nullable false, audits [not_null]),
    status (
      type VARCHAR,
      audits [accepted_values (values ["placed", "completed", "cancelled"])],
    ),
  ),
);
```

See [Audits](../audits.md) for built-in audits, custom audits, arguments, severity, and incremental run scope.
A column can also declare `key primary` or `references`; see [Declared keys](keys.md).

In incremental and snapshot models, an inline column can also declare `migrate_from <old column>` to rename the existing warehouse column in place and keep its history. See [Column migrations](column-migrations.md). Reusable `SCHEMA()` declarations don't accept `migrate_from`; a bound model adds it to an inherited column in its own header.

## Declaring nullability

A declared column is nullable unless it says `nullable false`. SQLBuild stores that on the table,
incremental and microbatch models it builds, with or without a contract:

```sql
MODEL (
  materialized incremental,
  columns (
    order_id (type INTEGER, nullable false),
    coupon_code (type VARCHAR),
  ),
);
```

`order_id` is stored `NOT NULL` and `coupon_code` is stored nullable. A build whose output holds a
`NULL` in a `nullable false` column fails with `R017` and writes nothing. Snapshots refuse such a
`NULL` the same way. Filter or `COALESCE` the `NULL` rows in the model's query, or remove
`nullable false`.

| Adapter | `nullable false` column | Other declared columns |
|---------|-------------------------|------------------------|
| ClickHouse | `T`, except key columns | `Nullable(T)`, except key columns |
| SQL Server | `NOT NULL` | nullable, except identity columns, which stay `NOT NULL` |
| BigQuery | `NULLABLE`; a `NULL` still fails with `R017` | `NULLABLE` |
| Every other adapter | `NOT NULL` | nullable |

Details:

- A ClickHouse key column keeps the type the model's query produces, because ClickHouse can't change
  a key column's type.
- An existing table keeps its stored nullability until it is rebuilt, for example with
  `--full-refresh`. Until then a `NULL` in a `nullable false` column still fails the build.
- A table model with a `nullable false` column needs `table_promotion_mode = "staged"`, the default.
  With `"immediate"` it fails before writing.

## Reusable schemas

When multiple models implement the same relation shape, declare it once in a schema role. SQLBuild discovers schema files recursively in each role.

| Location | Who can bind it |
|----------|-----------------|
| `sql/schemas/` | Models anywhere in the project |
| `<folder>/_sqlbuild/schemas/` | Models in `<folder>` and below |
| `<folder>/_sqlbuild/_schemas/` | Models directly in `<folder>` only |

A reusable schema must live under the nearest folder containing every model that binds it or
schema that extends it. A top-level schema bound only by models under `sql/models/marts/` fails to
compile with `S024` and names the destination, such as `sql/models/marts/_sqlbuild/_schemas/`. Binding
a schema that is not visible from the model's folder fails with `S006`. See
[Where to Put Declarations](../declaration-scopes/placement.md).

```sql
-- sql/schemas/orders/order.sql
SCHEMA (
  name order,
  description "Canonical staged order shape",
  columns (
    order_id (type INTEGER, nullable false, audits [not_null]),
    customer_id (type INTEGER, nullable false, audits [not_null]),
    status (type VARCHAR),
  ),
);
```

Bind a model with `model_schema`:

```sql
MODEL (
  materialized view,
  schema staging,
  model_schema order,
  contract enforced,
);
```

`schema staging` selects the warehouse destination schema. `model_schema order` selects reusable column metadata.

The reusable description becomes the model description when the model does not declare one. A model-owned description takes precedence.

## Model-local columns

A bound model may add output columns that are not part of the reusable shape:

```sql
MODEL (
  model_schema order,
  columns (
    ingestion_batch_id (type VARCHAR, nullable false),
  ),
  contract enforced,
);
```

Resolved schema columns retain their order and new model-local columns follow them. Use a named child schema when an extension is reusable; use inline columns for an extension owned by one model.

## Model-specific column audits

Audits in a reusable schema apply to every bound model. A model can add stricter audits to an inherited column by naming that column and declaring only `audits`:

```sql
MODEL (
  model_schema order,
  columns (
    order_id (audits [unique]),
  ),
);
```

The effective `order_id` keeps the reusable type, nullability, description, and `not_null` audit, then adds `unique`. A model cannot remove reusable audits or override inherited metadata. An inherited-column entry containing `type`, `nullable`, or `description` fails compilation. Identical audit instances are deduplicated.

## Inheritance

A reusable schema may extend one parent with additional columns:

```sql
SCHEMA (
  name sourced_order,
  extends order,
  columns (
    source (type VARCHAR, nullable false),
  ),
);
```

The parent must be visible from the child schema's owner folder, using the same rules as a model
binding a schema. Enum column types must likewise be visible from the schema's owner folder.

Inheritance may be transitive. Parent columns resolve before child columns. An inherited column cannot be redeclared or overridden in a child schema. SQLBuild rejects unknown parents, cycles, case-insensitive duplicates, and multiple parents.

## Contracts and rebuilds

A model's [contract](contracts.md) covers its full column list: the schema's
columns plus the ones the model adds.

Changing a column's name or type in a schema changes every model bound to it, or to a schema that
extends it. The plan shows those models as `Schema changed` and replays them as described in
[Replay decisions](../planning/replay-decisions.md). Changing nullability or a description
doesn't change the plan; see [Declaring nullability](#declaring-nullability) for when a table picks
up new nullability.
Changing an audit reruns that audit without changing the model.

## Limitations

Reusable schemas intentionally support a narrow ownership model:

- One optional parent, with transitive inheritance.
- Additive child and model-local output columns.
- Audit-only model augmentation of inherited columns, plus `migrate_from` column renames.
- No general column overrides, multiple inheritance, composition, mixins, parameters, or generated projections.
