<!-- generated-by: sqlbuild skills -->

# SQL References

> Read SQL models, sources, and seeds from Python nodes without creating SQL dependencies.

Online: https://sqlbuild.com/docs/concepts/python-nodes/sql-references/

Python nodes can **read** SQL models, sources, and seeds at runtime without creating a reverse SQL
dependency (see the [SQL boundary](overview.md#the-sql-boundary)).

## Declaring and resolving references

Declare SQL reads in `depends_on` with `model()`, `source()`, and `seed()` from `sqlbuild.refs`,
and resolve each relation at runtime with `ctx.relation(...)`:

```python
from sqlbuild.assets import asset
from sqlbuild.refs import model, seed, source

@asset(depends_on=[model("fact_orders"), source("raw_orders"), seed("country_codes")])
def export_orders(ctx):
    """Export orders."""
    relation = ctx.relation(model("fact_orders"))
    rows = ctx.query(f"SELECT * FROM {relation}").fetchall()
    return ctx.result(metadata={"rows": len(rows)})
```

Declaring a reference schedules the Python node after the SQL resource, and after any selected
model that resource reads when the build leaves the resource itself out. It also includes the edge in
`sqb dag` and selector expansion (`+asset:export_orders`, `fact_orders+`), and authorizes
`ctx.relation(...)` (unregistered references raise at runtime). `source(...)` respects
`defer_sources_to` just like `__source(...)` in SQL.

Never hard-code model, source, or seed table names in Python SQL—target schemas and deferral change
the actual relation name. Always resolve via `ctx.relation(...)`.

## Hard-coded relation names

SQLBuild guards `ctx.query()` and `ctx.execute_sql()` across assets, checks, loaders, and
[Python hooks](../models/hooks/python.md) against hard-coded project relation names
(including compatibility views for [renamed models](../models/migrations.md#old-names)):

- **Compile time:** Literal SQL strings or f-strings naming a project relation fail compilation
  with `P008` (qualify external tables that share a name with their schema).
- **Run time:** Dynamically constructed SQL referencing a project relation not obtained from
  `ctx.relation(...)`, `ctx.source(...)`, or `ctx.loader(...)` emits a `P008` warning and marks the
  node `WARN` without blocking execution.
- Relations resolved through the context helpers, external tables, `information_schema`, temp
  tables, CTE names, and direct `ctx.connection`/`ctx.adapter` calls are ignored.
- While migrating a project, disable both checks with
  [`[references] enforce_explicit = false`](../project-configuration.md#references).

## Depending on a job or a tag

To avoid listing individual models that may be renamed or split, depend on the end nodes of a job,
job group, or tag in an asset's or loader's `depends_on`:

```python
from sqlbuild.assets import asset
from sqlbuild.refs import job, tag

@asset(depends_on=(job("orders_job", exclude="tag:experimental"), tag("finance_inputs")))
def publish_revenue(ctx):
    """Publish revenue."""
    ...
```

- `job(name)` / `tag(name)` resolves at compile time to the set's **end nodes** (nodes in the
  selection nothing else in the set reads), with optional `exclude=` [selectors](../selectors.md).
- Edges participate in planning, `--changed`, selector expansion, `sqb dag`, and job-group
  ordering. Changes to a set's end nodes appear in `sqb plan` (and `wait_changes` in `--json`).
- These edges control ordering only—`ctx.relation(...)` still requires explicit `model()`/`source()`/`seed()`
  declarations, and column lineage stops at these edges.
- Missing/empty sets, cycles, job-group wait loops, and cross-location prefixes (`location:job`)
  fail compilation.

## Where references are allowed

| Node kind | Allowed SQL references |
| --- | --- |
| Assets & checks | `model()`, `source()`, `seed()`, plus `job()`/`tag()` (assets) |
| Python hooks | `@hook(reads=...)` with `model()`, `source()`, `seed()` ([Python Hooks](../models/hooks/python.md#declared-reads)) |
| Loaders | `ctx.source(...)` and `ctx.loader(...)` only (cannot read models/seeds directly) |
