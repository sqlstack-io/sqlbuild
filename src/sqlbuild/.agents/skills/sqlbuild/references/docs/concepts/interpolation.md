<!-- generated-by: sqlbuild skills -->

# Variables and placeholders

> How SQLBuild processes variables, context, and dynamic content in SQL and config.

Online: https://sqlbuild.com/docs/concepts/interpolation/

## Contents

- Syntax reference
- Project variables
- Environment variables
- Config value functions
- Context variables
- Deferred, audit, and hook parameters
- Compilation order

SQLBuild separates dynamic content into two non-overlapping layers:

- **`@` syntax** for executable SQL (models, SQL hooks, tests, audits, inline source expressions)
- **`${...}` syntax** for config values (TOML, YAML, and non-SQL `MODEL()` fields)

## Syntax reference

| Syntax | Where | Resolved |
| --- | --- | --- |
| `@enum("name").MEMBER` | Executable SQL | Compile time — validated enum member |
| `@const("name")` | Executable SQL | Compile time — typed constant or collection |
| `@sql.name(args)`, `@py.name(args)` | Executable SQL | Compile time — macro expansion |
| `@@name` | Executable SQL | Compile time — project variable |
| `@@ENV:NAME` | Executable SQL | Compile time — environment variable |
| `@@CTX:name` | SQL hooks only | Compile time — destination relation, target, run ID |
| `@@@name` | Model SQL | Runtime — custom materialization placeholder |
| `@name` / `@'name'` | Named SQL hooks & generic audits | Compile time — raw / SQL-literal parameter |
| `${ENV:...}`, `${CTX:...}`, `${coalesce(...)}` | TOML/YAML config values | Config compilation |

`@@CTX:` is SQL-hook-only so model SQL stays independent of its destination identity. Python hooks
read the same fields on `ctx.destination` ([`HookContext`](models/hooks/python.md#hook-context)).

Visibility of `@enum`, `@const`, and macros follows directory scope rules; see
[How Visibility Works](declaration-scopes/visibility.md).

## Project variables

Define project variables in `sqlbuild_project.toml`, override per target or in
`sqlbuild_local.toml`, or pass `--vars` on the CLI (highest precedence):

```toml
# sqlbuild_project.toml
[vars]
schema_prefix = "analytics"

[targets.prod.vars]
schema_prefix = "prod_analytics"
```

```sql
SELECT * FROM @@schema_prefix.customers
```

```bash
sqb build --vars '{"schema_prefix": "staging", "grants": {"primary_role": "analyst"}}'
sqb build --var schema_prefix=staging --var 'grants={"primary_role": "analyst"}'
```

Quote `--vars` JSON as one word: unquoted, a shell splits it at each space and removes its double
quotes. `--var KEY=VALUE` sets one variable and can be repeated. Its value is read as JSON when it
parses (`true`, `3`, `["a"]`) and as text otherwise, so `--var schema_prefix=staging` needs no quotes.
`--var` combines with `--vars` and wins for the same key; setting one key twice with `--var` is an error.
Like `--vars`, `--var` replaces a named job's variables rather than adding to them.

`@@name` in SQL accepts top-level scalar values only (`null` renders empty; arrays and objects
fail compilation). Access nested JSON structures through `ctx.vars` in Python macros:

```python
def grant_role(ctx):
    return ctx.vars["grants"]["primary_role"]
```

## Environment variables

Inject shell environment variables with `@@ENV:NAME` in SQL (fails compilation if unset):

```sql
SELECT *
FROM @@schema_prefix.customers
WHERE source_system = '@@ENV:SOURCE_SYSTEM'
```

## Config value functions

`${...}` config expressions support conditional and fallback functions:

```toml
[targets.dev]
schema = "${coalesce(ENV:WAREHOUSE_SCHEMA, 'DEV_${ENV:WAREHOUSE_USER}')}"
```

| Function | Returns |
| --- | --- |
| `coalesce(a, b, ...)` | First argument that is set and truthy, else the last argument |
| `if(condition, a, b)` | `a` if `condition` is truthy, else `b` |
| `eq(a, b)` / `ne(a, b)` | Text equality / inequality (`true` or `false`) |

Arguments can be project variables, `ENV:NAME`, `CTX:name`, `true`, `false`, `null`, quoted strings
(which may contain nested `${...}` templates), or nested calls. `null`, blank strings, `0`, and
`false` (case-insensitive) are falsy. Missing variables skip ahead in `coalesce`; if every argument
is missing, SQLBuild reports the last one. Escape literal `${...}` inside quotes with `\${...}`
(`\\${...}` inside double-quoted TOML/YAML strings).

## Context variables

Use `@@CTX:` in SQL hooks and `${CTX:...}` in TOML/YAML config:

```sql
post_hooks [inline_sql('GRANT SELECT ON @@CTX:destination.qualified TO analyst_role')],
```

Context keys can appear directly beside qualification dots:

```sql
CREATE FUNCTION @@CTX:destination.database.@@CTX:destination.schema.reconstruct_book()
RETURNS INTEGER LANGUAGE SQL AS 'SELECT 1'
```

| Variable | Value |
| --- | --- |
| `destination.qualified` | Fully qualified destination relation |
| `destination.database`, `destination.schema`, `destination.table` | Destination parts |
| `model.name`, `model.database`, `model.schema`, `model.alias` | Model identity fields |
| `run.target`, `run.id` | Active target name and run ID |

In Python macros, accept a `ctx` parameter (`MacroContext`) for `ctx.adapter_name`,
`ctx.sql_analysis_enabled`, `ctx.target_name`, and `ctx.vars`.

## Deferred, audit, and hook parameters

- **Deferred (`@@@name`):** Preserved through compilation for custom materializations to fill at
  runtime (for example `@@@partition_start`).
- **Generic audits & named SQL hooks (`@name` / `@'name'`):** `@name` inserts raw SQL; `@'name'`
  renders an escaped SQL literal. See [Audits](audits.md) and
  [SQL hooks](models/hooks/sql.md#sql-hook-arguments).

## Compilation order

1. **Config templates** (`${...}`) resolve during config compilation.
2. **Named SQL hook arguments** (`@name`, `@'name'`) substitute into hook bodies.
3. **Variables** (`@@name`, `@@ENV:NAME`, and `@@CTX:name` in SQL hooks) substitute.
4. **Enums, constants, and SQL macros** (`@sql.name(...)`) expand.
5. **Python macros** (`@py.name(...)`) expand.
6. **SQL analysis** validates the fully expanded SQL.

Python hook arguments are ordinary configuration values and are never SQL-expanded.
