<!-- generated-by: sqlbuild skills -->

# Hooks

> Run SQL or Python before and after a build or an individual model.

Online: https://sqlbuild.com/docs/concepts/models/hooks/

## Contents

- Configure run hooks
- Project layout
- Choose a hook type
- Configure model hooks
- Lifecycle and failure timing
- Names and identity

Use project hooks to run SQL or Python once per build or job, even when you select only some models.
Use model hooks to run before and after each materialization.

## Configure run hooks

In `sqlbuild_project.toml`, list hooks in the order they should run. For example, create an audit
schema before the first node and log an alert only if a node failed:

```toml
[hooks]
pre_run = ['inline_sql("CREATE SCHEMA IF NOT EXISTS audit")']
post_run = ['python("alert_on_failure")']
```

```python title="sql/hooks/python/alerts.py"
from sqlbuild.hooks import hook

@hook
def alert_on_failure(ctx):
    """Flag failed builds in the run log."""
    if ctx.run_failed:
        ctx.log.error(f"Build {ctx.run_id} failed")
```

`ctx.run_failed` in Python and `__run_failed()` in SQL are always false in `pre_run`. In
`post_run` they are true if any node failed, or, in a job group member on the server, if a failed
member held this member's nodes back. In SQL, `__run_failed()` becomes the warehouse's boolean
literal, which is `1` or `0` on SQL Server.

A failed `pre_run` stops the build before any node runs. `post_run` still runs when `max_duration`
stops the build, and its statements are stopped five minutes after the limit. A failed `post_run`
fails the build; when the build had already failed, the run's error names the build's failure
first, then the `post_run` failure. Run hooks have no model or destination, so calling `ctx.skip()`
raises an error.

Run hook SQL can call [Python UDFs](../functions.md#python-udfs). DuckDB keeps Python UDFs
per connection, so there a run hook sees only the ones the build creates or its selected nodes call.
A UDF that fails to load doesn't stop the run hooks; only a hook that calls it fails.

Preview the list with `sqb plan` or the Plan page. Neither executes hooks. After a build, check
the Run page for each hook's result.

## Project layout

Named hooks live under `sql/hooks/sql/` and `sql/hooks/python/` (subfolders organize files without
namespacing names) or under a folder's `_sqlbuild/` directory for narrower scope:

| Location | Who can call it |
| --- | --- |
| `sql/hooks/sql/`, `sql/hooks/python/` | Run hooks and models anywhere in the project |
| `<folder>/_sqlbuild/hooks/sql/`, `<folder>/_sqlbuild/hooks/python/` | Models in `<folder>` and below |
| `<folder>/_sqlbuild/_hooks/sql/`, `<folder>/_sqlbuild/_hooks/python/` | Models directly in `<folder>` only |

Hooks follow the same tightest-owner placement and visibility rules as macros (`S006` if not
visible, `S024` if placed too broadly). `inline_sql(...)` hooks belong to their model and have no
separate scope. See [Where to Put Declarations](../declaration-scopes/placement.md).

## Choose a hook type

<a id="reusable-sql-hooks"></a>
<a id="sql-hook-arguments"></a>
<a id="inline-sql-hooks"></a>
<a id="sql-compilation"></a>
<a id="python-hooks"></a>
<a id="hook-context"></a>
<a id="providers"></a>
<a id="skip-timing"></a>

Hook lists (`pre_run`, `post_run`, `pre_hooks` and `post_hooks`) require typed entries. Bare SQL strings and singular
`pre_hook`/`post_hook` keys are invalid:

| Entry | Definition | Use |
| --- | --- | --- |
| [`inline_sql("...")`](hooks/sql.md#inline-sql-hooks) | SQL in the hook list | Short statements |
| [`sql("name", args...)`](hooks/sql.md) | Reusable `.sql` file in a `hooks/sql/` role | Shared, parameterized SQL |
| [`python("name", args...)`](hooks/python.md) | `@hook` function in a `hooks/python/` role | Control flow, providers, queries, or skips |

## Configure model hooks

Mix SQL and Python entries freely; they execute in authored order:

```sql
MODEL (
  description "One row per order",
  materialized table,
  pre_hooks [
    inline_sql("INSERT INTO audit.build_log VALUES ('starting')"),
  ],
  post_hooks [
    sql(
      "grant_access",
      relation: "@@CTX:destination.qualified",
      role: "analyst_role",
    ),
    python("notify_complete", channel: "#data-builds"),
  ],
);

SELECT 1 AS id
```

<a id="failure-timing"></a>

## Lifecycle and failure timing

- **Pre-hooks** run before materialization. A failed pre-hook or a Python `ctx.skip(...)` stops the
  remaining pre-hooks and prevents the model from running.
- **Post-hooks** run after warehouse mutation and audits. They are not promotion gates: if a
  post-hook fails, the relation has already been updated. Use a pre-hook, contract, or pre-promotion
  audit to block materialization.
- A Python post-hook returning `ctx.skip(..., mode="hard")` stops remaining post-hooks and blocks
  downstream nodes; `mode="soft"` skips remaining post-hooks without automatically blocking
  downstream nodes.

## Names and identity

Hook names share the project-wide resource namespace with models, sources, seeds, functions, and
Python nodes. Changing a hook's body, arguments, order, or first-party Python dependencies changes
the consuming model's version identity and marks it stale in change-aware planning. Hooks run as
part of their model's lifecycle rather than as independently scheduled nodes.

See the language-specific pages for full syntax and diagnostics:

- [SQL hooks](hooks/sql.md)
- [Python hooks](hooks/python.md)
