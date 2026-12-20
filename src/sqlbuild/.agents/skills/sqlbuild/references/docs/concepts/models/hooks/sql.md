<!-- generated-by: sqlbuild skills -->

# SQL Hooks

> Define, parameterize, compile, and invoke reusable or inline SQL lifecycle hooks.

Online: https://sqlbuild.com/docs/concepts/models/hooks/sql/

## Contents

- Reusable SQL hooks
- SQL hook arguments
- Inline SQL hooks
- Compile-time context
- Read models, sources, and seeds
- Validation and execution

SQL hooks execute one rendered SQL statement payload before or after model materialization. See the
[Hooks overview](../hooks.md) for lifecycle ordering, failure timing, and scope.

## Reusable SQL hooks

Place `.sql` files under `sql/hooks/sql/` (or a scoped `_sqlbuild/hooks/sql/` role; see
[Project layout](../hooks.md#project-layout)). Files starting with `_` are skipped.
Each file defines one hook named after its filename stem and starts with a `HOOK(...)` header
containing a required non-empty `description`:

**`sql/hooks/sql/permissions/grant_access.sql`**

```sql
HOOK (
  description "Grant a warehouse role access to the model relation"
);

GRANT SELECT ON @relation TO @role
```

Invoke it from `pre_hooks` or `post_hooks` with named `key: value` arguments:

```sql
MODEL (
  description "Orders",
  materialized table,
  post_hooks [
    sql(
      "grant_access",
      relation: "@@CTX:destination.qualified",
      role: "analyst_role",
    ),
  ],
);

SELECT 1 AS id
```

## SQL hook arguments

| Syntax | Behavior |
| --- | --- |
| `@name` | Raw substitution (relations, identifiers, SQL fragments) |
| `@'name'` | Escaped SQL literal (strings single-quoted with embedded quotes escaped) |

```sql
-- sql/hooks/sql/record_access.sql
HOOK (description "Record access configuration");

INSERT INTO audit.access_log (relation_name, role_name)
VALUES (@'relation', @'role')
```

Booleans render as `TRUE`/`FALSE`, numbers directly, `null` as `NULL`, and lists as
comma-separated items (raw or quoted per item). Every referenced parameter is required and every
supplied argument must be used; maps are rejected. Use `@'name'` for data values and reserve
`@name` for trusted SQL structure.

## Inline SQL hooks

Use `inline_sql("...")` with a single quoted SQL string for short model-specific statements:

```sql
MODEL (
  description "Example model",
  materialized table,
  post_hooks [
    inline_sql("GRANT SELECT ON @@CTX:destination.qualified TO analyst_role"),
  ],
);

SELECT 1 AS id
```

## Compile-time context

Both named and inline SQL hooks support project variables (`@@var`), environment variables
(`@@ENV:VAR`), hook context (`@@CTX:...`), enums/constants, and macros. `${...}` config syntax is
invalid inside SQL hooks.

Named hook arguments substitute first, so `relation: "@@CTX:destination.qualified"` resolves to the
invoking model's destination. Inline hooks use declarations visible from their model file; named
hooks use declarations visible from the hook's own owner folder
([How Visibility Works](../../declaration-scopes/visibility.md#which-file-controls-visibility)).

| Variable | Value |
| --- | --- |
| `@@CTX:destination.qualified` | Fully qualified destination relation |
| `@@CTX:destination.database`, `destination.schema`, `destination.table` | Destination parts |
| `@@CTX:model.name`, `model.database`, `model.schema`, `model.alias` | Model identity fields |
| `@@CTX:run.target`, `@@CTX:run.id` | Active target name and run ID |

In semantic files, `@@CTX:key` means the querying caller's value instead; see
[Semantic files](../../semantic-layer.md#semantic-files).

## Read models, sources, and seeds

SQL hooks can reference project resources with `__ref("...")`, `__source("...")`, and
`__seed("...")` directly or as typed macro arguments:

```sql
MODEL (
  description "One row per order",
  materialized table,
  pre_hooks [
    inline_sql('DELETE FROM @@CTX:destination.qualified WHERE order_id IN (SELECT order_id FROM __ref("cancelled_orders"))'),
  ],
  post_hooks [sql("record_counts")],
);

SELECT order_id FROM __ref("stg_orders")
```

References resolve with adapter quoting, deferral, and target overrides, and follow the same rules
as [declared Python hook reads](python.md#declared-reads):

- The model waits for read resources when both are in the build (without expanding selection).
- Reading a resource downstream of the hook's own model fails compilation (`P007`); use
  `@@CTX:destination.qualified` for the model itself.
- Unknown references fail compilation. References produced dynamically by a macro fail with `P006`.
- Named hooks must still be visible under [scope rules](../hooks.md#project-layout).

## Validation and execution

Each hook entry runs as one adapter `execute` call—use separate hook entries when ordering between
multiple statements matters. SQL analysis validates expanded hook SQL by default; for
warehouse-specific administrative DDL that SQL analysis does not parse, disable SQL analysis on the
model or pass `--no-sql-analysis`.
