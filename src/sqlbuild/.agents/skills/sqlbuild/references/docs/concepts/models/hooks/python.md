<!-- generated-by: sqlbuild skills -->

# Python Hooks

> Define Python lifecycle hooks with runtime context, providers, SQL access, and skips.

Online: https://sqlbuild.com/docs/concepts/models/hooks/python/

## Contents

- Define a Python hook
- Declared reads
- Invoke a Python hook
- Hook context
- Providers
- Skips, failures, and identity

Python hooks run model lifecycle logic that needs Python control flow, providers, warehouse
queries, logging, or skip decisions. See the [Hooks overview](../hooks.md) for
lifecycle ordering, failure timing, and identity rules.

## Define a Python hook

Place `@hook`-decorated functions under `sql/hooks/python/` (or a scoped `_sqlbuild/hooks/python/`
role; see [Project layout](../hooks.md#project-layout)). Files named `__init__.py`
or starting with `_` are skipped; imported hooks are not re-registered.

```python
# sql/hooks/python/notifications.py
from sqlbuild.hooks import hook

@hook
def notify_complete(ctx, channel="#data-builds"):
    """Notify complete."""
    ctx.log.info(f"Notify {channel}: {ctx.model_name} completed during {ctx.phase}")
```

The hook name defaults to the function name. `@hook` accepts optional `name`, `description` (or a
function docstring; required), and `reads`.

## Declared reads

Declare any project models, sources, or seeds the hook queries via `reads` and resolve them with
`ctx.relation(...)`:

```python
from sqlbuild.hooks import hook
from sqlbuild.refs import model

@hook(reads=model("dim_customers"))
def refresh_lookup(ctx):
    """Refresh lookup."""
    customers = ctx.relation(model("dim_customers"))
    ctx.execute_sql(f"CREATE OR REPLACE TABLE customer_lookup AS SELECT * FROM {customers}")
```

`reads` accepts a single `model(...)`, `source(...)`, or `seed(...)` reference from `sqlbuild.refs`
or a list of them. Unregistered references raise at runtime
([Python SQL references](../../python-nodes/sql-references.md)).

- The model waits for declared reads when both are in the build (partial builds read existing
  relations). Reading a downstream resource of the hooked model fails compilation (`P007`); use
  `ctx.destination` for the model itself.
- In Dagster, declared reads do not add asset-graph edges (same as audit reads).
- Hard-coded project relation names in `ctx.query()` or `ctx.execute_sql()` fail compilation
  ([Hard-coded relation names](../../python-nodes/sql-references.md#hard-coded-relation-names)).
- Named hooks still follow [scope rules](../hooks.md#project-layout). For SQL hooks,
  see [Read models, sources, and seeds](sql.md#read-models-sources-and-seeds).

## Invoke a Python hook

```sql
MODEL (
  description "Example model",
  materialized table,
  post_hooks [
    python("notify_complete", channel: "#model-alerts"),
  ],
);

SELECT 1 AS id
```

Arguments are ordinary configuration values (not SQL-expanded) and are validated against the hook's
signature at compile time (`**kwargs` accepts arbitrary keys). Hooks must return `None` or
`ctx.skip(...)`.

## Hook context

Accept a `HookContext` parameter named `ctx`, `context`, `_ctx`, or `hook_context` (in any
position):

| Field | Description |
| --- | --- |
| `ctx.model_name`, `ctx.phase`, `ctx.hook_name`, `ctx.hook_index` | Model, phase (`pre_hooks`/`post_hooks`), hook name, and 0-based index |
| `ctx.run_id`, `ctx.target`, `ctx.target_config`, `ctx.vars` | Run ID, target, target schemas ([Target settings](../../python-nodes/overview.md#target-settings)), and vars |
| `ctx.destination` | Destination relation metadata |
| `ctx.relation(ref)` | Adapter-qualified relation for a [declared read](#declared-reads) |
| `ctx.adapter_name`, `ctx.adapter`, `ctx.connection` | Active adapter and live connection |
| `ctx.execute_sql(sql)`, `ctx.query(sql)` | Execute SQL or fetch rows |
| `ctx.log.info(msg)`, `.warning(msg)`, `.error(msg)` | Emit structured events (print stays in stdout) |
| `ctx.skip(reason="...", mode="soft")` | Return a `"soft"` or `"hard"` skip (keyword-only) |
| `ctx.providers` | Access discovered [providers](../../python-nodes/providers.md) |

## Providers

Inject providers by parameter name or read them from `ctx.providers`:

```python
@hook
def notify_complete(ctx, slack_notifier):
    """Notify complete."""
    slack_notifier.send(f"Model {ctx.model_name} built successfully")
```

## Skips, failures, and identity

Returning `ctx.skip(...)` stops remaining hooks in the current phase; exceptions fail that phase
([Lifecycle and failure timing](../hooks.md#lifecycle-and-failure-timing)). Hook
invocations and code hashes participate in model identity
([Names and identity](../hooks.md#names-and-identity)), and executed hooks record
their own fingerprints.
