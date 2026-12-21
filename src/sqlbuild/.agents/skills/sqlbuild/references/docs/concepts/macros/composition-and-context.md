<!-- generated-by: sqlbuild skills -->

# Python Macro Composition and Context

> Compose Python macros through imports, and use adapter, target, constants and enums.

Online: https://sqlbuild.com/docs/concepts/macros/composition-and-context/

## Contents

- Compose helpers in one file
- Compose macros from different files
- Macro output is final SQL
- Nested calls written in SQL
- Write a macro as a Jinja template
- Macro context

[Python macros](python-macros.md) are Python functions, so they compose through
ordinary Python calls. A macro returns final SQL; SQLBuild does not treat its output as another
layer of macro source. [SQL macros](sql-macros.md#compose-macros) compose by
calling each other in their bodies.

## Compose helpers in one file

Use underscore-prefixed helpers for implementation details that should not be callable from SQL:

```python
# sql/macros/python/currency.py
def _divide_by_100(expression: str) -> str:
    return f"({expression} / 100.0)"

def cents_to_dollars(expression: str) -> str:
    return f"ROUND({_divide_by_100(expression)}, 2)"
```

Only `cents_to_dollars` is exported as a SQLBuild macro.

Public macros in the same file are also ordinary Python functions and may call one another:

```python
def add_tax(expression: str) -> str:
    return f"({expression} * 1.2)"

def round_money(expression: str) -> str:
    return f"ROUND({expression}, 2)"

def formatted_total(expression: str) -> str:
    return round_money(add_tax(expression))
```

## Compose macros from different files

Import another project macro when it is visible from the importing macro file:

```python
# sql/macros/python/orders.py
from sql.macros.python.currency import add_tax, round_money

def formatted_order_total(expression: str) -> str:
    return round_money(add_tax(expression))
```

SQLBuild records the imported macro files as dependencies. It rejects an import when the target
macro is outside the importing file's declaration scope or when imports form a cycle.

Imported functions do not become duplicate exports from the importing file. In the example above,
`add_tax` and `round_money` retain their original identities; only `formatted_order_total` is newly
exported by `orders.py`.

The same visibility direction applies to scoped macros:

- A scoped macro may import a project-wide macro.
- A scoped macro may import a macro available from its own or an ancestor directory.
- A project-wide macro cannot import a narrower macro.
- A macro cannot import from a sibling or unrelated scope.

See [Declarations and Scopes](../declaration-scopes.md) when macros are stored under `sql/macros/`
or `_macros/`.

## Macro output is final SQL

Do not return SQL containing another `@py.name()` call:

```python
# Invalid: creates another macro-expansion layer.
def formatted_order_total(expression: str) -> str:
    return f"@py.round_money(@py.add_tax({expression!r}))"
```

SQLBuild rejects this output. Import and call the Python functions instead:

```python
from sql.macros.python.currency import add_tax, round_money

def formatted_order_total(expression: str) -> str:
    return round_money(add_tax(expression))
```

This keeps macro behavior readable in Python and ensures one expansion produces final SQL.

## Nested calls written in SQL

The SQL author may explicitly pass one macro's result to another:

```sql
SELECT @py.round_money(@py.add_tax("subtotal")) AS order_total
```

SQLBuild evaluates `add_tax` first and passes its returned string to `round_money`. This is not a
second expansion of generated output: both calls are visible in the SQL source.

Inner macros may return any Python value accepted by the outer macro. A macro used directly in SQL
must return a string.

## Write a macro as a Jinja template

A macro converted from dbt can keep its Jinja body. Install the dbt extra with
`pip install "sqlbuild[dbt]"`, then return `jinja(template, ...)` from `sqlbuild.macros`, passing the
template's values and every macro it calls by keyword:

```python
# sql/models/marts/_sqlbuild/_macros/python/labels.py
from sqlbuild.macros import jinja as _jinja, override as _override
from sql.macros.python.strings import concat

@_override(replaces="dbt.macro shop.customer_label")
def customer_label(name_column: str, tier_column: str) -> str:
    return _jinja(
        """{{ concat([name_column, "' ('", tier_column, "')'"]) }}""",
        name_column=name_column,
        tier_column=tier_column,
        concat=concat,
    )
```

SQLBuild records each macro passed by keyword, here `concat`, as a call: it is a dependency of
`customer_label`, and its import follows the same scope rules as a direct call.

`override` records the dbt macro a function replaces, with optional `reason`, `differs` and
`unchecked` text. It returns the function unchanged.

Details:

- The template sees only the values passed in and dbt's `return(value)`, which ends the render
  with that value.
- A name not passed in fails the render. A missing attribute or item, such as `d.missing`,
  renders empty, as in dbt.
- Only a bare macro name passed as a keyword value counts as a call. Passing a macro
  positionally, or to any other function, fails with `P001`.
- Without the dbt extra, calling `jinja` fails with an `ImportError` that names `sqlbuild[dbt]`;
  `override` needs no extra.

## Macro context

When the first parameter is named `ctx`, SQLBuild passes a `MacroContext` with adapter, target,
project-variable and declaration information:

```python
# sql/macros/python/datetime.py
def timestamp_trunc(ctx, grain: str, expression: str) -> str:
    if ctx.adapter_name == "bigquery":
        return f"TIMESTAMP_TRUNC({expression}, {grain.upper()})"
    return f"DATE_TRUNC('{grain}', {expression})"
```

| Field | Description |
|-------|-------------|
| `adapter_name` | Active adapter, such as `duckdb` or `snowflake` |
| `sql_analysis_enabled` | Whether SQL analysis is enabled |
| `target_name` | Active target name, when selected |
| `vars` | Effective project variables after project, target, local, and CLI merging |

```python
def schema_qualified(ctx, table: str) -> str:
    schema = ctx.vars.get("schema_prefix", "public")
    return f"{schema}.{table}"
```

Use context when generated SQL genuinely differs by adapter or target. Prefer ordinary parameters
for values that the SQL caller should choose explicitly.

### Constants and enums

Python SQL macros receive the constants and enums visible to the SQL resource that calls them. Use
the typed mappings for Python control flow, and use the rendering methods when inserting a
declaration into generated SQL so quoting and collection syntax follow the active adapter:

```python
def minimum_order_filter(ctx) -> str:
    minimum = ctx.constants["minimum_order_value"]
    if minimum is None:  # The visible declaration explicitly has a NULL value.
        return "TRUE"
    return f"order_value >= {ctx.render_constant('minimum_order_value')}"

def active_status_filter(ctx) -> str:
    status = ctx.render_enum_member(enum_name="order_status", member_name="active")
    return f"status = {status}"
```

Callers can still pass explicit `@const(...)` or `@enum(...)` values as macro arguments. Context
lookups are intended for policy owned by the macro; both forms use the caller's declaration scope.

### Model and source columns

`ctx.columns(source=...)` and `ctx.columns(ref=...)` return a source's or a model's columns as
`(name, type)` pairs. Use them to generate a select list instead of restating every column:

```python
# sql/models/staging/_sqlbuild/_macros/python/columns.py
def typed_columns(ctx, source: str) -> str:
    return ", ".join(f"{name}::{kind}" for name, kind in ctx.columns(source=source))
```

```sql
SELECT @py.typed_columns('raw_orders')
FROM __source("raw_orders")
```

| Call | Returns |
|------|---------|
| `ctx.columns(source="raw_orders")` | The source's `columns` from its YAML, in declaration order |
| `ctx.columns(ref="stg_orders")` on a model with `contract enforced` | The model's `model_schema` columns, then the columns only its `MODEL` header lists |
| `ctx.columns(ref="stg_orders")` on any other model | Every column SQLBuild's SQL analysis infers from the model's SQL, in select order, each with its declared type or else its inferred type |

Without `contract enforced`, a declared column list only promises that those columns exist, so
`ctx.columns` returns every column the model selects. A declared type replaces the inferred type
of the column with the same name:

```sql
MODEL (
  description "Orders in major units",
  columns (order_id (type BIGINT, description "Order key")),
);

SELECT order_id, amount
FROM __ref("stg_orders")
```

Here `ctx.columns(ref="int_orders")` returns `order_id` as `BIGINT` and `amount` with the type
inferred from `stg_orders`. With `contract enforced`, the declaration decides which columns the
model has and their order, and a declared column without a type takes the inferred type of the
column with the same name.

- A type is `None` when neither the declaration nor the SQL analysis gives one, such as a column
  declared under `contract enforced` that the model's SQL doesn't select.
- The columns come from the project's declarations and SQL, never from the warehouse. Editing a
  declaration, or the SQL of a model whose inferred columns a macro reads, recompiles every model
  whose macros read them.
- A source that declares no columns fails with `P029`. Add them with
  `sqb contract generate --from <target> --select source:raw_orders --write`.
- A model without `contract enforced` fails with `P029` when its columns cannot be inferred: it
  selects `*` from a relation whose columns aren't known, SQL analysis is off
  (`--no-sql-validation`), or macros read each other's inferred columns in a cycle. Declare every
  column under `contract enforced` in its `MODEL` header.
- Function, source, audit and test macros can't read inferred columns, so there `ctx.columns(ref=...)`
  needs a model with `contract enforced`, and any other model fails with `P029`.
- An unknown name fails with `P029`, and so does a model whose `model_schema` names no public
  schema.
- Pass exactly one keyword with a name as text. Any other call, such as `ctx.columns("raw_orders")`,
  fails the macro call with `P001`.
