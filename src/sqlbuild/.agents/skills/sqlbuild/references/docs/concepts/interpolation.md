<!-- generated-by: sqlbuild skills -->

# Variables and placeholders

> How SQLBuild processes variables, context, and dynamic content in SQL and config.

Online: https://sqlbuild.com/docs/concepts/interpolation/

## Contents

- Syntax reference
- Project variables
- Environment variables
- Config value functions
- Writing a literal `${...}`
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
| `@@CTX:key` | Semantic file filters | Query time — the caller's value, bound as a typed literal |
| `@@@name` | Model SQL | Runtime — custom materialization placeholder |
| `@name` / `@'name'` | Named SQL hooks & generic audits | Compile time — raw / SQL-literal parameter |
| `${ENV:...}`, `${CTX:...}`, `${coalesce(...)}` | TOML/YAML config values | Config compilation |

In SQL, `@@CTX:` is hook-only so model SQL stays independent of its destination identity. Python hooks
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
sqb build --vars schema_prefix=staging --vars 'grants={"primary_role": "analyst"}'
```

`--vars` takes a JSON object or one `KEY=VALUE`, and can be repeated. Values merge from left to right,
key by key, so a later `--vars` wins for the same key. In `KEY=VALUE`, the value is read as JSON when
it parses (`true`, `3`, `["a"]`) and as text otherwise, so `--vars schema_prefix=staging` needs no
quotes. Quote JSON as one word: unquoted, a shell splits it at each space and removes its double
quotes. A build that names a job merges `--vars` with the job's variables the same way: `--vars`
wins for a variable both set, and the job's other variables still apply.

`@@name` in SQL accepts top-level scalar values only (`null` renders empty; arrays and objects
fail compilation). A decimal renders as a plain decimal literal, so `0.000001` stays `0.000001`
and `1e17` renders `100000000000000000.0`, which DuckDB, for example, reads as decimals rather than
doubles. A value that would need more than 38 digits, such as `1e37`, keeps its exponent form. For
floating-point math, cast the variable, as in `CAST(@@rate AS DOUBLE)`. Access nested JSON
structures through `ctx.vars` in Python macros:

```python
def grant_role(ctx):
    return ctx.vars["grants"]["primary_role"]
```

### Declaring a variable

A value in `[vars]` in `sqlbuild_project.toml` sets the variable's default and fixes its type.
For example, `lookback_days = 7` and `lookback_days = { default = 7 }` both require integer
overrides. Use a `[vars.<name>]` table to add a description or limit the allowed values.
Targets, `sqlbuild_local.toml`, jobs and `--vars` set plain values.

```toml
[vars.lookback_days]
default = 7
description = "Days of orders to reload."
allowed = [7, 14, 30]
```

| Key | Type | Meaning |
| --- | --- | --- |
| `default` | any value but a date or time | The project's value, and the type every layer must set |
| `description` | string | What the variable is for |
| `allowed` | list of text, numbers or booleans | The values the variable may take, from any layer |

All three keys are optional, and any other key fails with `D001`. A `default` outside `allowed`
fails with `D001` when the config loads. A value from a target, the local file, a job or `--vars`
that doesn't match the default's type, or isn't in `allowed`, fails compilation with `P001`:

```text
error[P001]: variable 'lookback_days' must be an integer, as its default is, but is set to 'seven'
error[P001]: variable 'lookback_days' is set to 10, which is not one of its allowed values: 7, 14, 30
```

Details:

- Every layer takes text, integers, decimals, booleans, lists and tables. A TOML date or time fails
  with `D001`; write it as text.
- An integer satisfies a decimal default. A boolean never satisfies a number, and `7` never matches
  an allowed `"7"`.
- `--vars batch=1` sets the integer `1`. For a text default, quote the value as JSON:
  `--vars 'batch="1"'`.
- Text a `${...}` template gives, such as `"${ENV:LOOKBACK_DAYS}"`, is read as JSON for a default
  that isn't text, so `LOOKBACK_DAYS=7` gives the integer `7` and `seven` fails with `P001`.
- Variables aren't for secrets, and their errors show the value. Keep passwords and tokens in
  [provider secrets](python-nodes/providers.md#secrets), or in `${ENV:NAME}` in
  [connection settings](../project-setup.md).
- Without `default`, a declared variable takes any type and has no value until another layer sets
  one. Without `allowed`, it takes any value of its type.
- In `sqlbuild_project.toml`, a table under `[vars]` declares a variable, so a table value goes in
  its `default`. Only the project file declares variables; elsewhere a table is a value.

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
is missing, SQLBuild reports the last one. Inside a quoted argument, escape a literal `${...}`
with `\${...}` (`\\${...}` inside double-quoted TOML/YAML strings).

## Writing a literal `${...}`

Write `$${...}` where a value should keep the text `${...}`:

```sql
MODEL (description "Orders priced in $${currency}.");
```

The model's description reads `Orders priced in ${currency}.` This works in every config value
SQLBuild expands, in TOML, YAML and MODEL headers, and a string project variable holding `$${...}`
reads `${...}` wherever it is used, `@@name` in SQL included. Values from the environment and
context are used exactly as they are set. To put a `$` right before a value, quote it:
`${'$'}${price}` reads `$5`.

Model, column and source descriptions still fill in project variables such as `${region}`. A
description that reads an environment variable itself, such as `${ENV:REGION}`, stops the compile
with an error naming the model, column or source. Write `$${ENV:REGION}` to keep the text. A
project variable set from an environment variable can still be used in a description, and its value
then reaches the catalog and warehouse comments.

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
