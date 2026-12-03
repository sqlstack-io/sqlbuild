<!-- generated-by: sqlbuild skills -->

# Hooks

> Run SQL or Python lifecycle hooks around model materialization.

Online: https://sqlbuild.com/docs/concepts/models/hooks/

Pre-hooks and post-hooks run before and after model materialization. Use SQL hooks for warehouse
statements and Python hooks for control flow, providers, queries, and skip decisions.

## Project layout

Named hooks live under `sql/hooks/sql/` and `sql/hooks/python/` (subfolders organize files without
namespacing names) or under a folder's `_sqlbuild/` directory for narrower scope:

| Location | Who can call it |
| --- | --- |
| `sql/hooks/sql/`, `sql/hooks/python/` | Models anywhere in the project |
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

Hook lists (`pre_hooks` and `post_hooks`) require typed entries—bare SQL strings and singular
`pre_hook`/`post_hook` keys are invalid:

| Entry | Definition | Use |
| --- | --- | --- |
| [`inline_sql("...")`](hooks/sql.md#inline-sql-hooks) | SQL written in the model header | Short, model-specific SQL |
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
