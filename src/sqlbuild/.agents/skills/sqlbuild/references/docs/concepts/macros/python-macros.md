<!-- generated-by: sqlbuild skills -->

# Python Macros

> Write Python functions that generate SQL at compile time when the SQL needs logic.

Online: https://sqlbuild.com/docs/concepts/macros/python-macros/

## Contents

- Create a Python macro
- Call a Python macro
- Arguments
- Typed reference arguments
- Keep implementation details private
- Use Python macros in tests
- Use Python macros in hooks
- Macros must be deterministic
- Next steps

A Python macro is a Python function that returns SQL during compilation. Use one when generating
the SQL needs logic: loops, conditions on arguments, the adapter or target, or project context.
When the SQL needs no logic, a [SQL macro](sql-macros.md) is simpler and the
compiler can see inside it. See [Macros](../macros.md) for how the two kinds compare.

## Create a Python macro

Put project-wide Python macros in Python files under `sql/macros/python/`. Folder-scoped macros use the
same layout, such as `sql/models/marts/_sqlbuild/_macros/python/`.

Every public function defined by a macro file becomes callable from SQL:

```python
# sql/macros/python/currency.py
def cents_to_dollars(expression: str) -> str:
    """Convert a cents expression to dollars."""
    return f"ROUND(CAST({expression} AS DOUBLE) / 100, 2)"
```

## Call a Python macro

Call it with `@py.name(...)`:

```sql
MODEL (
  description "One row per order",
  materialized table,
  tags [marts],
);

SELECT
  order_id,
  @py.cents_to_dollars("amount_cents") AS amount_dollars
FROM __ref("stg_orders")
```

During compilation, SQLBuild replaces the call with the function's returned SQL:

```sql
ROUND(CAST(amount_cents AS DOUBLE) / 100, 2)
```

A macro used directly in SQL must return a string.

## Arguments

Macro calls accept Python literal values:

- Strings: `"value"` or `'value'`
- Numbers: `42`, `3.14`, `-1`
- Booleans: `True`, `False`
- Lists: `[1, 2, 3]`
- Dictionaries: `{"key": "value"}`
- `None`
- The result of another macro call, including a SQL macro, as in
  `@py.bracket(@sql.cents_to_dollars(o.amount_cents))`
- `__ref("model")`, `__source("source")`, and `__seed("seed")` references, alone or inside lists
  and dictionaries

These inputs are rejected with an error. In a model body the error names the file line and
column; elsewhere it names the position within the macro's arguments:

- bytes (`b"text"`), complex numbers (`2j`), f-strings, and `...`
- a keyword argument passed twice, such as `@py.lit(a=1, a=2)`, which Python also rejects
- lone surrogate escapes such as `"\ud800"`; write a character outside the Basic Multilingual
  Plane as one escape, such as `"\U0001F600"`, rather than as a surrogate pair
- `\N{...}` naming a multi-character named sequence; `\N` escapes name one character
- two values with no comma between them

Positional and keyword arguments are supported:

```sql
@py.mock_orders(count=5, status="completed")
```

Use quoted strings when passing SQL expressions such as column names. The macro decides how to
place that text into its returned SQL.

## Typed reference arguments

Pass the models, sources, and seeds a macro reads as reference arguments:

```sql
SELECT * FROM @py.union_all([__ref("orders_eu"), __ref("orders_us")])
```

The macro receives each reference as a typed `SqlResourceRef` from `sqlbuild.refs`, the same type
Python nodes use. It has `kind` and `name` attributes, and formatting it into SQL renders the
relation with the adapter's quoting:

```python
# sql/models/marts/_sqlbuild/_macros/python/unions.py
from sqlbuild.refs import SqlResourceRef

def union_all(relations: list[SqlResourceRef]) -> str:
    return " UNION ALL ".join(f"SELECT order_id FROM {relation}" for relation in relations)
```

The dependency belongs to the model that makes the call. The graph, column lineage, and
declaration scopes treat `@py.union_all([__ref("orders_eu"), __ref("orders_us")])` exactly like a
model that wrote `__ref("orders_eu")` and `__ref("orders_us")` itself.

### References in macro output

A macro must not produce references on its own. Any `__ref()`, `__source()`, or `__seed()` in a
macro's expanded output fails to compile with `P006`, whether the macro's Python code wrote it or
it arrived as a quoted string argument such as `@py.wrap('__ref("stg_orders")')`:

```text
error[P006]: model:order_summary depends on model:stg_orders through macro orders_base()
  model: order_summary
  --> sql/models/marts/_sqlbuild/_macros/python/orders.py
  = help: write the reference in the model, or pass it in: @py.orders_base(__ref("stg_orders"))
  = help: the current value is [references] enforce_explicit = true (from sqlbuild_project.toml or its default); while migrating a project, to allow macro-generated references, set this in sqlbuild_project.toml:
            [references]
            enforce_explicit = false
```

A dependency hidden inside a macro is invisible to reviewers of the model file and bypasses
declaration scopes. For projects migrating from other tools,
[`[references] enforce_explicit = false`](../project-configuration.md#references) allows
macro-generated references project-wide.

## Keep implementation details private

Only public functions defined with `def` at the file's top level are exported as macros. Prefix
helpers, constants, classes, and type aliases with `_`:

```python
# sql/macros/python/orders.py
_DEFAULT_STATUS = "completed"

def _status_filter(status: str) -> str:
    return f"status = '{status}'"

def completed_orders() -> str:
    return _status_filter(_DEFAULT_STATUS)
```

Here, SQL may call `@py.completed_orders()`. `_status_filter` and `_DEFAULT_STATUS` remain ordinary
Python implementation details.

A public function defined inside a top-level `if`, `try`, `with`, loop, or `match` block is an error
that names its line; prefix it with `_`. Other names bound inside such a block, such as an optional
import's `except ImportError: yaml = None` fallback, need no prefix unless they hold a function.

Imported functions are not re-exported as new macros from the importing file.

## Use Python macros in tests

Tests are SQL, so they can use macros as reusable fixture generators:

```python
# tests/unit/orders/_sqlbuild/_macros/python/order_fixtures.py
def mock_orders(count: int = 1) -> str:
    rows = [
        f"SELECT {i} AS id, {i * 100} AS customer_id, 'completed' AS status"
        for i in range(1, count + 1)
    ]
    return " UNION ALL ".join(rows)
```

```sql
TEST();

WITH
__source__raw__orders AS (
  @py.mock_orders(3)
),
__expected__stg_orders AS (
  SELECT 1 AS order_id, 100 AS customer_id, 'completed' AS status
  UNION ALL
  SELECT 2 AS order_id, 200 AS customer_id, 'completed' AS status
  UNION ALL
  SELECT 3 AS order_id, 300 AS customer_id, 'completed' AS status
)
```

See [where a test-only macro lives](../macros.md#macros-used-only-by-tests).

## Use Python macros in hooks

Macros work inside inline and named SQL hooks:

```python
# sql/macros/python/permissions.py
def grant_target(target: str) -> str:
    return f"GRANT SELECT ON {target} TO analyst_role"
```

```sql
MODEL (
  description "Example model",
  post_hooks [inline_sql('@py.grant_target(@@CTX:destination.qualified)')],
);

SELECT 1 AS id
```

See [SQL Hooks](../models/hooks/sql.md) for hook lifecycle and context syntax.

## Macros must be deterministic

A macro must return the same result whenever it is called with the same arguments and sees the same
context. Avoid module-level state such as counters, random values, the current time, and reads of
files or environment variables that the call does not receive.

SQLBuild relies on this contract to reuse macro results across and within compiles:

- [Compile reuse](../../cli/compile.md) replays an unchanged compile without running macros again.
- Identical macro calls in a project may be evaluated once and reused.
- Macro call results are cached between compiles under `target/cache/` and recomputed when macros,
  Python files, configuration, declarations, variables, or the target change.

Pass every input a macro depends on through its arguments (including `@@ENV:NAME` and `@@var`),
`ctx.vars`, `ctx.target_name`, `ctx.adapter_name`, visible constants and enums, or environment
variables starting with `SQLBUILD_` or `SQB_`. A macro whose output depends on anything else may
return a stale result.

## Next steps

    Import macros and read adapter, target, and vars.
    Typed, logic-free SQL fragments.
